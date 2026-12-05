import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Dragging a tab: along its own bar to put it somewhere else in the
/// row, or onto another window's bar to move its document there.
@MainActor
@Suite("Tab dragging")
struct TabDragTests {
    private func window(_ session: EngineSession, texts: [String], at origin: NSPoint = .zero) throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: texts[0]), contentSize: NSSize(width: 900, height: 400)
        )
        for text in texts.dropFirst() {
            controller.open(try EditorDocument.untitled(in: session, text: text))
        }
        controller.window?.setFrameOrigin(origin)
        controller.window?.layoutIfNeeded()
        // No test may put the real alert up.
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        // Only the windows a test makes are anywhere to drop a tab.
        controller.tabDropTargets = { [] }
        return controller
    }

    private func texts(_ controller: EditorWindowController) -> [String] {
        controller.tabs.map { (try? $0.document.text(in: TextRange(start: 0, end: 1000))) ?? "?" }
    }

    /// Sends the bar a press, drags, or a release at `point`, a point in
    /// the bar's own terms.
    private func mouse(_ bar: TabBarView, _ type: NSEvent.EventType, at point: NSPoint) throws {
        let window = try #require(bar.window)
        let event = try #require(NSEvent.mouseEvent(
            with: type, location: bar.convert(point, to: nil), modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
        switch type {
        case .leftMouseDown: bar.mouseDown(with: event)
        case .leftMouseDragged: bar.mouseDragged(with: event)
        default: bar.mouseUp(with: event)
        }
    }

    /// Presses at `from`, drags to `to` in a few steps, and lets go.
    private func drag(_ bar: TabBarView, from: NSPoint, to: NSPoint) throws {
        try mouse(bar, .leftMouseDown, at: from)
        for step in 1...4 {
            let part = CGFloat(step) / 4
            try mouse(bar, .leftMouseDragged, at: NSPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part))
        }
        try mouse(bar, .leftMouseUp, at: to)
    }

    /// Where `point`, in the terms of `other`'s bar, is in `bar`'s.
    private func point(_ point: NSPoint, in other: TabBarView, seenFrom bar: TabBarView) throws -> NSPoint {
        let otherWindow = try #require(other.window)
        let window = try #require(bar.window)
        let screen = otherWindow.convertPoint(toScreen: other.convert(point, to: nil))
        return bar.convert(window.convertPoint(fromScreen: screen), from: nil)
    }

    private func middle(_ rect: CGRect) -> NSPoint {
        NSPoint(x: rect.midX, y: rect.midY)
    }

    @Test("Dragging a tab along the bar puts it in the gap it is let go at, and shows it")
    func reorder() throws {
        let session = try EngineSession()
        let controller = try window(session, texts: ["a", "b", "c"])
        let bar = controller.tabBar
        let frames = bar.tabFrames()
        try #require(frames.count == 3)
        var changed = 0
        controller.onStateChange = { changed += 1 }
        // The first, past the middle of the last: after it.
        try drag(bar, from: middle(frames[0]), to: NSPoint(x: frames[2].maxX - 10, y: frames[2].midY))
        #expect(texts(controller) == ["b", "c", "a"])
        #expect(controller.currentTab === controller.tabs[2], "the dragged tab is the one shown")
        #expect(bar.items.map(\.isCurrent) == [false, false, true])
        #expect(changed > 0, "the session hears of the new order")
        // And back to the front.
        let moved = bar.tabFrames()
        try drag(bar, from: middle(moved[2]), to: NSPoint(x: moved[0].minX + 5, y: moved[0].midY))
        #expect(texts(controller) == ["a", "b", "c"])
    }

    @Test("A press that hardly moves is a click, and a drag to beside itself leaves the order alone")
    func noMove() throws {
        let session = try EngineSession()
        let controller = try window(session, texts: ["a", "b", "c"])
        let bar = controller.tabBar
        let frames = bar.tabFrames()
        try drag(bar, from: middle(frames[0]), to: NSPoint(x: frames[0].midX + 2, y: frames[0].midY))
        #expect(texts(controller) == ["a", "b", "c"])
        #expect(controller.currentTab === controller.tabs[0], "the click showed it")
        try drag(bar, from: middle(frames[1]), to: NSPoint(x: frames[1].maxX - 4, y: frames[1].midY))
        #expect(texts(controller) == ["a", "b", "c"])
    }

    @Test("A tab dropped on another window's bar moves there with its unsaved text and its place")
    func toAnotherWindow() throws {
        let session = try EngineSession()
        let source = try window(session, texts: ["one", "two\nlines\nhere"])
        let target = try window(session, texts: ["x", "y"], at: NSPoint(x: 1200, y: 0))
        source.tabDropTargets = { [target] }
        let moving = source.tabs[1]
        // Typed in, so unsaved, and the caret somewhere of its own.
        source.select(moving)
        try moving.document.move(.documentStart)
        try moving.document.move(.down)
        source.editor.insertText("new ", replacementRange: NSRange(location: NSNotFound, length: 0))
        let caret = try moving.document.info().caret
        #expect(moving.isDirty)

        let from = middle(source.tabBar.tabFrames()[1])
        let targetFrames = target.tabBar.tabFrames()
        // Between the target's two tabs.
        let drop = try point(NSPoint(x: targetFrames[1].minX + 2, y: targetFrames[1].midY), in: target.tabBar, seenFrom: source.tabBar)
        try drag(source.tabBar, from: from, to: drop)

        #expect(source.tabs.count == 1)
        #expect(texts(source) == ["one"])
        #expect(texts(target) == ["x", "two\nnew lines\nhere", "y"])
        #expect(target.tabs[1] === moving, "the same tab, not a copy")
        #expect(target.currentTab === moving, "and it is shown")
        #expect(target.editorDocument.id == moving.id)
        #expect(try target.editorDocument.info().caret == caret)
        // (Text an untitled document is made with is unsaved too.)
        #expect(target.tabBar.items[1].isDirty, "still unsaved")
        #expect(target.tabBar.items.map(\.isCurrent) == [false, true, false])
        // Typing in it now goes to the same document, in its new window.
        target.editor.insertText("!", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(texts(target)[1] == "two\nnew !lines\nhere")
        // Closing the source asks nothing about what it no longer has.
        source.window?.close()
        #expect(texts(target)[1] == "two\nnew !lines\nhere", "the document lives on")
    }

    @Test("A tab let go of where there is no drift window stays where it was")
    func nowhere() throws {
        let session = try EngineSession()
        let source = try window(session, texts: ["one", "two"])
        let target = try window(session, texts: ["x"], at: NSPoint(x: 1200, y: 0))
        source.tabDropTargets = { [target] }
        let frames = source.tabBar.tabFrames()
        // Well below the target's bar, in its text.
        let below = try point(NSPoint(x: 100, y: 300), in: target.tabBar, seenFrom: source.tabBar)
        try drag(source.tabBar, from: middle(frames[1]), to: below)
        #expect(texts(source) == ["one", "two"])
        #expect(texts(target) == ["x"])
    }

    @Test("A window with one tab takes a dropped tab where its bar would be")
    func toOneTab() throws {
        let session = try EngineSession()
        let source = try window(session, texts: ["one", "two"])
        let target = try window(session, texts: ["x"], at: NSPoint(x: 1200, y: 0))
        source.tabDropTargets = { [target] }
        #expect(target.tabBar.isHidden)
        // Just under the title bar, at the right: after its one tab.
        let drop = try point(NSPoint(x: target.tabBar.bounds.maxX - 20, y: 4), in: target.tabBar, seenFrom: source.tabBar)
        try drag(source.tabBar, from: middle(source.tabBar.tabFrames()[0]), to: drop)
        #expect(texts(source) == ["two"])
        #expect(texts(target) == ["x", "one"])
        #expect(!target.tabBar.isHidden)
    }

    @Test("A window whose last tab is moved to another closes, and the document goes on in the other")
    func lastTab() throws {
        let session = try EngineSession()
        let source = try window(session, texts: ["only"])
        let target = try window(session, texts: ["x"], at: NSPoint(x: 1200, y: 0))
        var closed = false
        source.onClose = { _ in closed = true }
        try source.editorDocument.move(.documentStart)
        source.editor.insertText("the ", replacementRange: NSRange(location: NSNotFound, length: 0))
        let tab = source.tabs[0]
        source.move(tab, to: target, at: 0)
        #expect(closed, "the window it left closed, asking nothing")
        #expect(texts(target) == ["the only", "x"])
        #expect(target.currentTab === tab)
        #expect(target.tabs[0].isDirty)
    }
}
