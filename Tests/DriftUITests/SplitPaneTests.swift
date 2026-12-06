import AppKit
import CDrift
import DriftCore
import Testing
@testable import DriftUI

/// A window split into panes: several editors on one document, each with
/// its own cursors and scroll position.
@MainActor
@Suite("Split panes")
struct SplitPaneTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)

    /// A window on `document`, 801 points wide so two panes get 400 each.
    private func controller(on document: EditorDocument) -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(document: document, contentSize: NSSize(width: 801, height: 600))
        controller.grid.animation = .off
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// A window on a new document holding `text`, the caret at the start.
    private func controller(_ text: String = "") throws -> EditorWindowController {
        let document = try EditorDocument.untitled(in: EngineSession())
        if !text.isEmpty {
            try document.insert(text)
            try document.move(.documentStart)
        }
        return controller(on: document)
    }

    private func lines(_ view: EditorView) -> [String] {
        view.document.session.withViewport(view: view.document.view, firstLine: 0, count: 10000) { viewport in
            (0..<Int(viewport.line_count)).map { index in
                let line = viewport.lines[index]
                return String(decoding: UnsafeBufferPointer(start: line.text, count: Int(line.text_len)), as: UTF8.self)
            }
        } ?? []
    }

    private func place(_ view: EditorView, line: UInt64, column: UInt64 = 0) throws {
        try view.document.setCursor(TextPosition(line: line, column: column))
        view.documentDidChangeElsewhere()
    }

    private func item(_ action: Selector) -> NSMenuItem {
        NSMenuItem(title: "", action: action, keyEquivalent: "")
    }

    private func numbered(_ count: Int) -> String {
        (1...count).map { "line \($0)" }.joined(separator: "\n")
    }

    // MARK: Splitting

    @Test("A window starts as one pane")
    func onePane() throws {
        let controller = try controller("one")
        #expect(controller.editors.count == 1)
        #expect(controller.editor === controller.editors[0])
        #expect(controller.grid.arrangement.panes == [0])
        #expect(controller.editor.frame.size == controller.grid.bounds.size)
    }

    @Test("Split Right opens a second pane on the same document, where you were, and gives it the keyboard")
    func splitRight() throws {
        let controller = try controller("one\ntwo\nthree")
        try place(controller.editor, line: 1, column: 2)
        controller.splitRight(nil)
        controller.window?.layoutIfNeeded()

        #expect(controller.editors.count == 2)
        try #require(controller.editors.count == 2)
        let (first, second) = (controller.editors[0], controller.editors[1])
        #expect(second.document.id == first.document.id)
        #expect(second.document.view != first.document.view)
        #expect(controller.editor === second)
        #expect(controller.window?.firstResponder === second)
        #expect(second.caret == TextPosition(line: 1, column: 2))
        #expect(first.caret == TextPosition(line: 1, column: 2))
        // Each pane has its own tab bar across its top, and its text
        // under that.
        let bar = controller.grid.headerHeight
        #expect(bar > 0)
        #expect(first.frame == NSRect(x: 0, y: bar, width: 400, height: controller.grid.bounds.height - bar))
        #expect(second.frame == NSRect(x: 401, y: bar, width: 400, height: controller.grid.bounds.height - bar))
    }

    @Test("Split Down puts the new pane underneath")
    func splitDown() throws {
        let controller = try controller("one")
        controller.splitDown(nil)
        controller.window?.layoutIfNeeded()
        #expect(controller.editors.count == 2)
        try #require(controller.editors.count == 2)
        let (first, second) = (controller.editors[0], controller.editors[1])
        #expect(controller.editor === second)
        // Each under its own tab bar.
        let bar = controller.grid.headerHeight
        #expect(first.frame.minY == bar)
        #expect(second.frame.minY == first.frame.maxY + 1 + bar)
        #expect(first.frame.width == controller.grid.bounds.width)
        #expect(second.frame.width == controller.grid.bounds.width)
    }

    @Test("A split starts scrolled to where the pane it came from is")
    func splitKeepsTheScroll() throws {
        let controller = try controller(numbered(400))
        try place(controller.editor, line: 300)
        let scrolled = controller.editor.scrollOffset.y
        #expect(scrolled > 0)
        controller.splitRight(nil)
        controller.window?.layoutIfNeeded()
        try #require(controller.editors.count == 2)
        #expect(controller.editors[1].scrollOffset.y == scrolled)
        #expect(controller.editors[0].scrollOffset.y == scrolled)
    }

    // MARK: One document, two panes

    @Test("What is typed in one pane shows in the other, which keeps its own place")
    func typingShowsInBoth() throws {
        let controller = try controller("one\ntwo")
        controller.splitRight(nil)
        try #require(controller.editors.count == 2)
        let (first, second) = (controller.editors[0], controller.editors[1])
        try place(second, line: 1, column: 3)

        first.insertText("X\n", replacementRange: noRange)
        #expect(lines(first) == ["X", "one", "two"])
        #expect(lines(second) == ["X", "one", "two"])
        #expect(first.caret == TextPosition(line: 1, column: 0))
        #expect(second.caret == TextPosition(line: 2, column: 3), "carried down a line with its text")
        #expect(second.selectedRange() == NSRange(location: 9, length: 0))

        second.insertText("!", replacementRange: noRange)
        #expect(lines(first) == ["X", "one", "two!"])
        #expect(first.caret == TextPosition(line: 1, column: 0), "untouched: the change was after it")
    }

    @Test("A selection in one pane is not a selection in the other")
    func selectionsAreSeparate() throws {
        let controller = try controller("one two")
        controller.splitRight(nil)
        try #require(controller.editors.count == 2)
        let (first, second) = (controller.editors[0], controller.editors[1])
        second.selectAll(nil)
        #expect(second.selectedRange() == NSRange(location: 0, length: 7))
        #expect(first.selectedRange() == NSRange(location: 0, length: 0))
        // Typing over the selection in one pane leaves one caret in each.
        second.insertText("x", replacementRange: noRange)
        #expect(lines(first) == ["x"])
        #expect(first.selectedRange() == NSRange(location: 0, length: 0))
    }

    @Test("The other pane keeps its caret where it is on screen when lines are added above it")
    func theOtherPaneStaysPut() throws {
        let controller = try controller(numbered(200))
        controller.splitRight(nil)
        controller.window?.layoutIfNeeded()
        try #require(controller.editors.count == 2)
        let (first, second) = (controller.editors[0], controller.editors[1])
        try place(second, line: 150)
        let before = second.caretRect().minY
        #expect(before > 0)

        first.insertText("\n\n\n", replacementRange: noRange)
        #expect(second.caret.line == 153)
        #expect(second.caretRect().minY == before)
    }

    @Test("Undo in one pane undoes what the other typed")
    func undoAcrossPanes() throws {
        let controller = try controller("one")
        controller.splitRight(nil)
        try #require(controller.editors.count == 2)
        let (first, second) = (controller.editors[0], controller.editors[1])
        first.insertText("zero ", replacementRange: noRange)
        #expect(lines(second) == ["zero one"])
        second.undo(nil)
        #expect(lines(first) == ["one"])
        #expect(first.caret == TextPosition(line: 0, column: 0))
    }

    // MARK: Closing

    @Test("Close Pane closes the pane with the keyboard, and its view in the engine")
    func closePane() throws {
        let controller = try controller("one")
        controller.splitRight(nil)
        try #require(controller.editors.count == 2)
        let (first, second) = (controller.editors[0], controller.editors[1])
        controller.closePane(nil)
        controller.window?.layoutIfNeeded()

        #expect(controller.editors.count == 1)
        #expect(controller.editor === first)
        #expect(controller.window?.firstResponder === first)
        #expect(second.superview == nil)
        #expect(first.frame.size == controller.grid.bounds.size)
        #expect(throws: EngineError.self) { try second.document.refresh() }
        // The document is still open in the pane that is left.
        first.insertText("zero ", replacementRange: noRange)
        #expect(lines(first) == ["zero one"])
    }

    @Test("With one pane, Close Pane closes the window")
    func closeLastPane() throws {
        let controller = try controller()
        var closed = false
        controller.onClose = { _ in closed = true }
        controller.closePane(nil)
        #expect(closed)
    }

    // MARK: Moving between panes

    /// `[0 | (1 / 2)]` with the keyboard in pane 2.
    private func threePanes(_ text: String = "one") throws -> EditorWindowController {
        let controller = try controller(text)
        controller.splitRight(nil)
        controller.splitDown(nil)
        controller.window?.layoutIfNeeded()
        try #require(controller.editors.count == 3)
        return controller
    }

    @Test("The keyboard moves between panes by direction")
    func focusByDirection() throws {
        let controller = try threePanes()
        let panes = controller.editors
        #expect(panes.count == 3)
        #expect(controller.editor === panes[2])

        controller.focusPaneUp(nil)
        #expect(controller.editor === panes[1])
        #expect(controller.window?.firstResponder === panes[1])
        controller.focusPaneLeft(nil)
        #expect(controller.editor === panes[0])
        controller.focusPaneLeft(nil)
        #expect(controller.editor === panes[0], "there is nothing further left")
        controller.focusPaneRight(nil)
        #expect(controller.editor === panes[1])
        controller.focusPaneDown(nil)
        #expect(controller.editor === panes[2])
    }

    @Test("Clicking into a pane makes it the one commands go to")
    func focusFollowsTheResponder() throws {
        let controller = try threePanes()
        let panes = controller.editors
        controller.window?.makeFirstResponder(panes[0])
        #expect(controller.editor === panes[0])
        controller.splitDown(nil)
        try #require(controller.editors.count == 4)
        #expect(controller.editors[1] === controller.editor, "the new pane is under pane 0, not under the last one")
    }

    // MARK: Resizing

    @Test("Resizing moves the divider, and equalizing puts it back")
    func resizeAndEqualize() throws {
        let controller = try controller("one")
        controller.splitRight(nil)
        controller.window?.layoutIfNeeded()
        let first = controller.editors[0]
        #expect(first.frame.width == 400)
        controller.resizePaneRight(nil)
        controller.window?.layoutIfNeeded()
        #expect(first.frame.width == 400 + EditorWindowController.resizeStep)
        controller.resizePaneLeft(nil)
        controller.resizePaneLeft(nil)
        controller.window?.layoutIfNeeded()
        #expect(first.frame.width == 400 - EditorWindowController.resizeStep)
        controller.equalizePanes(nil)
        controller.window?.layoutIfNeeded()
        #expect(first.frame.width == 400)
    }

    @Test("Zoom gives one pane the window and hides the rest, until it is zoomed again")
    func zoom() throws {
        let controller = try threePanes()
        let panes = controller.editors
        controller.zoomPane(nil)
        controller.window?.layoutIfNeeded()
        // All of it but its own tab bar.
        let bar = controller.grid.headerHeight
        #expect(panes[2].frame == controller.grid.bounds.divided(atDistance: bar, from: .minYEdge).remainder)
        #expect(!panes[2].isHidden)
        #expect(panes[0].isHidden && panes[1].isHidden)
        controller.zoomPane(nil)
        controller.window?.layoutIfNeeded()
        #expect(panes.allSatisfy { !$0.isHidden })
        #expect(panes[2].frame.width == 400)
    }

    @Test("Moving to another pane ends a zoom")
    func zoomEndsOnFocusMove() throws {
        let controller = try threePanes()
        controller.zoomPane(nil)
        controller.focusPaneUp(nil)
        controller.window?.layoutIfNeeded()
        #expect(controller.grid.arrangement.zoomed == nil)
        #expect(controller.editor === controller.editors[1])
        #expect(controller.editors.allSatisfy { !$0.isHidden })
    }

    // MARK: Menus

    @Test("Pane commands that have nothing to act on are disabled")
    func menuValidation() throws {
        let controller = try controller("one")
        let needTwo = [
            #selector(EditorWindowController.focusPaneLeft(_:)), #selector(EditorWindowController.focusPaneRight(_:)),
            #selector(EditorWindowController.focusPaneUp(_:)), #selector(EditorWindowController.focusPaneDown(_:)),
            #selector(EditorWindowController.resizePaneLeft(_:)), #selector(EditorWindowController.resizePaneRight(_:)),
            #selector(EditorWindowController.resizePaneUp(_:)), #selector(EditorWindowController.resizePaneDown(_:)),
            #selector(EditorWindowController.equalizePanes(_:)), #selector(EditorWindowController.zoomPane(_:)),
        ]
        let always = [
            #selector(EditorWindowController.splitRight(_:)), #selector(EditorWindowController.splitDown(_:)),
            #selector(EditorWindowController.closePane(_:)), #selector(EditorWindowController.saveDocument(_:)),
        ]
        for action in needTwo {
            #expect(!controller.validateMenuItem(item(action)), "\(action) with one pane")
        }
        for action in always {
            #expect(controller.validateMenuItem(item(action)), "\(action) with one pane")
        }
        controller.splitRight(nil)
        for action in needTwo + always {
            #expect(controller.validateMenuItem(item(action)), "\(action) with two panes")
        }
    }

    // MARK: The look

    @Test("A new theme reaches every pane and the dividers")
    func themeReachesEveryPane() throws {
        let controller = try threePanes()
        var theme = EditorTheme.standard
        theme.text = .systemPink
        theme.divider = .systemGreen
        controller.theme = theme
        #expect(controller.editors.allSatisfy { $0.theme.text == .systemPink })
        #expect(controller.grid.dividerColor == .systemGreen)
        controller.splitRight(nil)
        #expect(controller.editor.theme.text == .systemPink, "and panes opened later")
    }

    /// How many pixels of the first line of text are nearly white.
    private func brightTextPixels(_ view: EditorView) throws -> Int {
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
        let area = NSRect(x: view.textOrigin.x, y: view.textOrigin.y, width: view.characterWidth * 8, height: view.lineHeight)
        var bright = 0
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in Int(area.minX * scale)..<Int(area.maxX * scale) {
                guard let color = bitmap.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                if (color.redComponent + color.greenComponent + color.blueComponent) / 3 > 0.75 { bright += 1 }
            }
        }
        return bright
    }

    @Test("A pane without the keyboard is faded, as Ghostty fades an unfocused split")
    func unfocusedPanesFade() throws {
        let controller = try controller("MMMMMMMM")
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.unfocusedOpacity = 0.5
        controller.theme = theme
        #expect(try brightTextPixels(controller.editor) > 100)

        controller.splitRight(nil)
        controller.window?.layoutIfNeeded()
        try #require(controller.editors.count == 2)
        let (first, second) = (controller.editors[0], controller.editors[1])
        #expect(try brightTextPixels(second) > 100, "the pane with the keyboard is at full strength")
        #expect(try brightTextPixels(first) == 0, "white at half strength over black is grey")

        theme.unfocusedOpacity = 1
        controller.theme = theme
        #expect(try brightTextPixels(first) > 100, "1 turns the fading off")
    }

    @Test("A window's only pane is never faded")
    func aLonePaneIsNotFaded() throws {
        let controller = try controller("MMMMMMMM")
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.unfocusedOpacity = 0.5
        controller.theme = theme
        controller.window?.makeFirstResponder(nil)
        #expect(try brightTextPixels(controller.editor) > 100)
    }

    // MARK: Sessions

    @Test("A split window is saved and put back: panes, places, and the keyboard")
    func session() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-split-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("long.txt")
        try Data(numbered(300).utf8).write(to: file)

        let original = controller(on: try EditorDocument.open(path: file.path, in: EngineSession()))
        original.splitRight(nil)
        original.splitDown(nil)
        original.window?.layoutIfNeeded()
        try #require(original.editors.count == 3)
        for (editor, line) in zip(original.editors, [5, 120, 250] as [UInt64]) {
            try place(editor, line: line)
        }
        original.resizePaneLeft(nil)
        original.window?.makeFirstResponder(original.editors[1])
        original.refresh()

        let saved = try #require(original.sessionWindow())
        let split = try #require(saved.split)
        #expect(split.layout == original.grid.arrangement)
        #expect(split.panes.map(\.caret.line) == [5, 120, 250])
        #expect(split.panes.map(\.scroll.y) == original.editors.map { Double($0.scrollOffset.y) })
        #expect(split.focus == 1)
        #expect(saved.caret.line == 120, "the window's own caret is the focused pane's")

        let restored = controller(on: try EditorDocument.open(path: file.path, in: EngineSession()))
        restored.restore(saved)
        restored.window?.layoutIfNeeded()
        try #require(restored.editors.count == 3)
        #expect(restored.grid.arrangement == split.layout)
        #expect(restored.editors.map(\.caret.line) == [5, 120, 250])
        #expect(restored.editors.map(\.scrollOffset.y) == original.editors.map(\.scrollOffset.y))
        #expect(restored.editor === restored.editors[1])
        #expect(Set(restored.editors.map(\.document.view)).count == 3)
    }

    @Test("A window of one pane is saved without a split")
    func sessionOfOnePane() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-split-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("short.txt")
        try Data("one\ntwo\n".utf8).write(to: file)
        let controller = controller(on: try EditorDocument.open(path: file.path, in: EngineSession()))
        controller.refresh()
        #expect(try #require(controller.sessionWindow()).split == nil)
    }
}

/// The view that holds the panes, with plain views standing in for editors.
@MainActor
@Suite("PaneGridView")
struct PaneGridViewTests {
    private func grid() -> (PaneGridView, NSView) {
        let first = NSView()
        let grid = PaneGridView(first: first)
        grid.animation = .off
        grid.frame = NSRect(x: 0, y: 0, width: 801, height: 601)
        grid.layoutSubtreeIfNeeded()
        return (grid, first)
    }

    @Test("Views are placed where the layout says")
    func placement() {
        let (grid, first) = grid()
        #expect(first.frame == grid.bounds)
        #expect(grid.pane(of: first) == 0)
        #expect(grid.view(for: 0) === first)

        let second = NSView()
        let pane = grid.split(0, toward: .right, adding: second)
        grid.layoutSubtreeIfNeeded()
        #expect(pane == 1)
        #expect(second.superview === grid)
        #expect(first.frame == NSRect(x: 0, y: 0, width: 400, height: 601))
        #expect(second.frame == NSRect(x: 401, y: 0, width: 400, height: 601))
        #expect(grid.view(for: 1) === second)

        let stray = NSView()
        #expect(grid.split(9, toward: .down, adding: stray) == nil)
        #expect(stray.superview == nil)
        #expect(grid.pane(of: stray) == nil)
    }

    @Test("Closing a pane removes its view and gives the space back")
    func closing() {
        let (grid, first) = grid()
        let second = NSView()
        grid.split(0, toward: .down, adding: second)
        #expect(grid.close(0) == 1)
        grid.layoutSubtreeIfNeeded()
        #expect(first.superview == nil)
        #expect(second.frame == grid.bounds)
        #expect(grid.close(1) == nil, "the last pane stays")
        #expect(second.superview === grid)
    }

    @Test("The grid follows its own size")
    func resizing() {
        let (grid, first) = grid()
        let second = NSView()
        grid.split(0, toward: .right, adding: second)
        grid.frame = NSRect(x: 0, y: 0, width: 1001, height: 301)
        grid.layoutSubtreeIfNeeded()
        #expect(first.frame == NSRect(x: 0, y: 0, width: 500, height: 301))
        #expect(second.frame == NSRect(x: 501, y: 0, width: 500, height: 301))
    }

    @Test("A divider moves when asked, and says so")
    func dividers() {
        let (grid, first) = grid()
        grid.split(0, toward: .right, adding: NSView())
        var changes = 0
        grid.onLayoutChange = { changes += 1 }
        grid.moveDivider([], to: 300)
        grid.layoutSubtreeIfNeeded()
        #expect(first.frame.width == 300)
        #expect(changes == 1)
    }

    @Test("A click near a divider lands on the divider, and elsewhere on the pane")
    func hitTesting() {
        let (grid, first) = grid()
        let second = NSView()
        grid.split(0, toward: .right, adding: second)
        grid.layoutSubtreeIfNeeded()
        #expect(grid.hitTest(NSPoint(x: 200, y: 300)) === first)
        #expect(grid.hitTest(NSPoint(x: 600, y: 300)) === second)
        for x in [398.0, 400.0, 403.0] {
            let hit = grid.hitTest(NSPoint(x: x, y: 300))
            #expect(hit != nil && hit !== first && hit !== second, "x = \(x)")
        }
    }

    @Test("A saved layout is put back with a view for each pane")
    func restoring() {
        let (grid, first) = grid()
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        layout.split(1, toward: .down)
        let views = [NSView(), NSView(), NSView()]
        #expect(grid.restore(layout, views: views))
        grid.layoutSubtreeIfNeeded()
        #expect(first.superview == nil)
        #expect(grid.arrangement == layout)
        #expect(views.map(\.frame) == [
            NSRect(x: 0, y: 0, width: 400, height: 601),
            NSRect(x: 401, y: 0, width: 400, height: 300),
            NSRect(x: 401, y: 301, width: 400, height: 300),
        ])
        // The wrong number of views is refused and nothing changes.
        #expect(!grid.restore(PaneLayout(), views: []))
        #expect(grid.arrangement == layout)
    }
}

@MainActor
@Suite("AnimationStyle curves")
struct AnimationCurveTests {
    @Test("Every curve starts at nothing and ends at all of it")
    func ends() {
        for style in [AnimationStyle.springy, .smooth] {
            #expect(abs(style.value(at: 0)) < 0.001)
            #expect(abs(style.value(at: 1) - 1) < 0.001)
            #expect(style.value(at: -3) == style.value(at: 0))
            #expect(style.value(at: 7) == style.value(at: 1))
        }
    }

    @Test("Springy overshoots and settles; smooth never passes the end")
    func shapes() {
        let steps = (0...100).map { Double($0) / 100 }
        let springy = steps.map(AnimationStyle.springy.value(at:))
        let smooth = steps.map(AnimationStyle.smooth.value(at:))
        #expect((springy.max() ?? 0) > 1.03)
        #expect((smooth.max() ?? 2) <= 1.0001)
        #expect(zip(smooth, smooth.dropFirst()).allSatisfy { $0 <= $1 + 0.0001 }, "smooth only moves forward")
        #expect(smooth[50] > 0.8, "and is most of the way there by half time")
    }

    @Test("Off is there at once")
    func off() {
        #expect(AnimationStyle.off.value(at: 0) == 1)
        #expect(AnimationStyle.off.value(at: 0.5) == 1)
    }
}
