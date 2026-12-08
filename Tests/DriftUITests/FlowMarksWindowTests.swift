import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The open flow path marked in every file it passes through: each
/// step's line tinted and dotted in whichever file it is in, the step
/// the list is on stronger, the marks staying on their text through
/// edits, and going when the path, the panel, or the folder does.
@MainActor
@Suite("Flow, marked in the files of a window")
struct FlowMarksWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n\n\ndef ping():\n    return eval(request.args['x'])\n"
    private static let db = "def run_query(q):\n    cursor.execute(q)\n"

    /// A window on a folder with two paths: one in app.py alone, on one
    /// line; one from app.py (its source on line 6, a call on 7) to
    /// store/db.py (its sink on 1). Looked through, with the second
    /// path open and the list on its own row.
    private func window() throws -> EditorWindowController {
        let folder = try FlowFolder(["app.py": Self.app, "store/db.py": Self.db, "notes.md": "words\n"])
        kept.folders.append(folder)
        let controller = try folder.window()
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
        let list = controller.flowPanel.list
        list.closeAll()
        list.select(1)
        list.toggleSelected()
        #expect(list.flows.open == 1)
        #expect(list.flows.selected == .path(1))
        return controller
    }

    /// The rows once the second path is open.
    private enum Row {
        static let source = 2, call = 3, sink = 4
    }

    private func front(_ controller: EditorWindowController) -> String {
        ((try? controller.editorDocument.info())?.path as NSString?)?.lastPathComponent ?? ""
    }

    @Test("Every step's line is marked in each file the path touches, whichever is shown, and the step the list is on is the stronger")
    func everyFile() throws {
        let controller = try window()
        let list = controller.flowPanel.list
        controller.openFile("store/db.py")
        controller.openFile("app.py")
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        #expect(controller.editor.flowSelectedLine == nil, "the list is on the path's own row")
        list.select(Row.sink)
        #expect(front(controller) == "db.py")
        #expect(controller.editor.flowMarks == [1: .sink])
        #expect(controller.editor.flowSelectedLine == 1)
        // Back to the other file's tab: its lines are still marked,
        // none of them the stronger.
        controller.openFile("app.py")
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        #expect(controller.editor.flowSelectedLine == nil)
        // The stronger mark moves with the list.
        list.select(Row.call)
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        #expect(controller.editor.flowSelectedLine == 7)
        list.select(Row.source)
        #expect(controller.editor.flowSelectedLine == 6)
    }

    @Test("Both files of the path are marked at once, side by side in two panes")
    func twoPanes() throws {
        let controller = try window()
        // The list shows the call in the pane there is; the new pane
        // beside it is then given the other file.
        controller.flowPanel.list.select(Row.call)
        #expect(front(controller) == "app.py")
        controller.splitRight(nil)
        controller.openFile("store/db.py")
        #expect(controller.editors.count == 2)
        let marks = controller.editors.map(\.flowMarks)
        #expect(marks.contains([6: .source, 7: .hop]), "\(marks)")
        #expect(marks.contains([1: .sink]), "\(marks)")
        #expect(controller.editors.compactMap(\.flowSelectedLine) == [7])
    }

    @Test("A file of the path opened after the step was chosen is marked as it opens")
    func openedLater() throws {
        let controller = try window()
        let list = controller.flowPanel.list
        list.select(Row.sink)
        // Moved off to a file that is not in the path, and back on to
        // one that was never open.
        controller.openFile("notes.md")
        #expect(controller.editor.flowMarks.isEmpty)
        #expect(controller.tabs.count == 2)
        controller.openFile("app.py")
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        #expect(controller.editor.flowSelectedLine == nil)
    }

    @Test("The marks go when the path is closed, when the flow panel is put away or gives the side to the tree, and come back with it")
    func cleared() throws {
        let controller = try window()
        let list = controller.flowPanel.list
        controller.openFile("app.py")
        list.select(Row.call)
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        // The side given to the tree.
        controller.showFiles(nil)
        #expect(controller.editor.flowMarks.isEmpty)
        #expect(controller.editor.flowSelectedLine == nil)
        controller.showFlows(nil)
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        #expect(controller.editor.flowSelectedLine == 7)
        // The side put away.
        controller.toggleSidebar(nil)
        #expect(controller.editor.flowMarks.isEmpty)
        controller.toggleSidebar(nil)
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        // The path closed.
        list.select(1)
        list.toggleSelected()
        #expect(list.flows.open == nil)
        #expect(controller.editor.flowMarks.isEmpty)
        #expect(controller.editor.flowSelectedLine == nil)
        controller.openFile("store/db.py")
        #expect(controller.editor.flowMarks.isEmpty)
    }

    @Test("The marks go when the folder closes, from every file that had them")
    func folderClosed() throws {
        let controller = try window()
        controller.openFile("store/db.py")
        controller.openFile("app.py")
        controller.flowPanel.list.select(Row.call)
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        controller.closeFolder(nil)
        #expect(controller.editor.flowMarks.isEmpty)
        #expect(controller.editor.flowSelectedLine == nil)
        let db = try #require(controller.tabs.first { ((try? $0.document.info())?.path as NSString?)?.lastPathComponent == "db.py" })
        controller.open(db.document)
        #expect(controller.editor.flowMarks.isEmpty)
    }

    @Test("A mark stays on its line's text when lines are typed above it, the stronger one too")
    func followsEdits() throws {
        let controller = try window()
        controller.openFile("app.py")
        controller.flowPanel.list.select(Row.call)
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        controller.goTo(TextPosition(line: 0, column: 0))
        controller.editor.insertText("# one\n# two\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(controller.editor.flowMarks == [8: .source, 9: .hop])
        #expect(controller.editor.flowSelectedLine == 9)
        // The list moving on does not put them back where they were.
        controller.flowPanel.list.select(Row.source)
        #expect(controller.editor.flowMarks == [8: .source, 9: .hop])
        #expect(controller.editor.flowSelectedLine == 8)
    }

    @Test("A step's line is tinted across, in the color of what it is, the step the list is on more strongly")
    func drawnLines() throws {
        let controller = try window()
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .clear
        theme.currentLine = .clear
        theme.syntax = Array(repeating: NSColor.clear, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        theme.changeMarks = [.clear, .clear, .clear]
        // A sink pure red, a source pure blue, a hop (the caret's
        // color) pure green.
        theme.problemMarks = [
            NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1), NSColor(srgbRed: 0, green: 0, blue: 1, alpha: 1),
            NSColor.clear, NSColor.clear,
        ]
        theme.caret = NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1)
        controller.theme = theme
        controller.openFile("app.py")
        controller.flowPanel.list.select(Row.call)
        controller.goTo(TextPosition(line: 0, column: 0))

        /// The color far along line `row`, past its text.
        func along(_ row: Int) throws -> (r: CGFloat, g: CGFloat, b: CGFloat) {
            let view = controller.editor
            let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
            view.cacheDisplay(in: view.bounds, to: bitmap)
            let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
            let y = view.textOrigin.y + (CGFloat(row) + 0.5) * view.lineHeight
            let color = try #require(bitmap.colorAt(x: Int((view.bounds.width - 40) * scale), y: Int(y * scale))?.usingColorSpace(.sRGB))
            return (color.redComponent, color.greenComponent, color.blueComponent)
        }
        let source = try along(6), call = try along(7), plain = try along(5)
        #expect(source.b > 0.05, "the source's line is tinted blue: \(source)")
        #expect(source.r < 0.02 && source.g < 0.02, "\(source)")
        #expect(call.g > 0.05, "the call's line is tinted green: \(call)")
        #expect(call.g > source.b * 1.5, "the step the list is on more strongly: \(call) against \(source)")
        #expect(plain.r < 0.02 && plain.g < 0.02 && plain.b < 0.02, "a line that is no step is not tinted: \(plain)")
    }

    /// The window, with the path that is all on one line open instead:
    /// `    return eval(request.args['x'])`, line 11 of app.py.
    private func oneLineWindow() throws -> EditorWindowController {
        let controller = try window()
        let list = controller.flowPanel.list
        list.closeAll()
        list.select(0)
        list.toggleSelected()
        #expect(list.flows.open == 0)
        #expect(list.flows.paths[0].isOnOneLine)
        controller.openFile("app.py")
        return controller
    }

    @Test("On a path all on one line, the step the list is on is its own text, boxed, and moves along the line from source to sink")
    func oneLineSpans() throws {
        let controller = try oneLineWindow()
        let list = controller.flowPanel.list
        let steps = list.flows.paths[0].steps
        try #require(steps.count == 2)
        let (source, sink) = (steps[0].at, steps[1].at)
        #expect(source.line == 11 && sink.line == 11)
        let line = "    return eval(request.args['x'])" as NSString
        func text(_ at: Flow.Place) -> String {
            line.substring(with: NSRange(location: Int(at.column), length: Int(at.endColumn - at.column)))
        }
        #expect(text(source).hasPrefix("request"), "\(text(source))")
        #expect(text(sink).hasPrefix("eval"), "\(text(sink))")
        // The path's own row: both boxed, neither filled.
        #expect(controller.editor.flowSpans.map(\.selected) == [false, false])
        list.select(1)
        let onSource = controller.editor.flowSpans
        #expect(onSource.last == FlowMarks.Span(
            line: 11, column: source.column, endColumn: source.endColumn, kind: .source, selected: true
        ), "\(onSource)")
        #expect(onSource.filter(\.selected).count == 1)
        list.select(2)
        let onSink = controller.editor.flowSpans
        #expect(onSink.last == FlowMarks.Span(
            line: 11, column: sink.column, endColumn: sink.endColumn, kind: .sink, selected: true
        ), "\(onSink)")
        #expect(onSink.filter(\.selected).count == 1)
        // The margin's line is the same either way: it is the box that
        // moves.
        #expect(controller.editor.flowMarks == [11: .source])
        #expect(controller.editor.flowSelectedLine == 11)
        // The list says the path is on one line, and shows each step's
        // own text in its line, bold.
        #expect(list.flows.paths[0].summary.contains("on one line"))
        for step in steps {
            let code = list.code(of: step)
            let span = try #require(step.shownSpan)
            let font = code.attribute(.font, at: span.lowerBound, effectiveRange: nil) as? NSFont
            #expect(font?.fontDescriptor.symbolicTraits.contains(.bold) == true, "\(step.title)")
            let before = code.attribute(.font, at: 0, effectiveRange: nil) as? NSFont
            #expect(before?.fontDescriptor.symbolicTraits.contains(.bold) == false)
            #expect((code.string as NSString).substring(with: NSRange(span)) == text(step.at).prefix(span.count).description)
        }
    }

    @Test("A step's text follows its line through an edit above it, and is left out once an edit leaves its line too short")
    func spansFollowEdits() throws {
        let controller = try oneLineWindow()
        controller.flowPanel.list.select(2)
        let sink = try #require(controller.editor.flowSpans.last)
        controller.goTo(TextPosition(line: 0, column: 0))
        controller.editor.insertText("# one\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(controller.editor.flowSpans.last?.line == 12)
        #expect(controller.editor.flowSpans.last?.column == sink.column)
        // The line cut short: the editor draws no box past its end.
        let cut = FlowMarks.Span(line: 12, column: sink.column, endColumn: sink.endColumn, kind: .sink, selected: true)
        #expect(cut.columns(on: sink.column + 1) == nil)
    }

    @Test("The box of the step the list is on is drawn over its own text, and moves to the sink's when the list does")
    func drawnSpans() throws {
        let controller = try oneLineWindow()
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .clear
        theme.currentLine = .clear
        theme.syntax = Array(repeating: NSColor.clear, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        theme.changeMarks = [.clear, .clear, .clear]
        theme.selection = .clear
        // A sink pure red, a source pure blue.
        theme.problemMarks = [
            NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1), NSColor(srgbRed: 0, green: 0, blue: 1, alpha: 1),
            NSColor.clear, NSColor.clear,
        ]
        theme.caret = .clear
        controller.theme = theme
        controller.goTo(TextPosition(line: 0, column: 0))
        let list = controller.flowPanel.list
        let steps = list.flows.paths[0].steps
        let (source, sink) = (steps[0].at, steps[1].at)

        /// The color at the middle of column `column` of line 11.
        func at(_ column: UInt64) throws -> (r: CGFloat, g: CGFloat, b: CGFloat) {
            let view = controller.editor
            let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
            view.cacheDisplay(in: view.bounds, to: bitmap)
            let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
            let x = view.textOrigin.x + (CGFloat(column) + 0.5) * view.characterWidth
            let y = view.textOrigin.y + 11.5 * view.lineHeight
            let color = try #require(bitmap.colorAt(x: Int(x * scale), y: Int(y * scale))?.usingColorSpace(.sRGB))
            return (color.redComponent, color.greenComponent, color.blueComponent)
        }
        // Where only the sink is (`eval`), and where the source is.
        let onlySink = sink.column + 1
        try #require(onlySink < source.column)
        let middle = (source.column + source.endColumn) / 2
        let lineEnd: UInt64 = 60

        list.select(1)
        let sourceBoxed = try at(middle), sinkPlain = try at(onlySink), past = try at(lineEnd)
        #expect(sourceBoxed.b > past.b + 0.2, "the source's text is filled blue: \(sourceBoxed) against \(past)")
        #expect(sinkPlain.r < 0.05, "the sink's text is not filled: \(sinkPlain)")

        list.select(2)
        let sinkBoxed = try at(onlySink), sourceNow = try at(middle)
        #expect(sinkBoxed.r > 0.2, "the sink's text is filled red: \(sinkBoxed)")
        #expect(sourceNow.b < sourceBoxed.b - 0.2, "the source's text is no longer filled: \(sourceNow) against \(sourceBoxed)")

        // A picture of it in the look a person sees, when asked for
        // (DRIFT_FLOW_PICTURE=path.png).
        let snapshot = controller.editor
        if let picture = ProcessInfo.processInfo.environment["DRIFT_FLOW_PICTURE"],
           let bitmap = snapshot.bitmapImageRepForCachingDisplay(in: snapshot.bounds) {
            controller.theme = .standard
            snapshot.cacheDisplay(in: snapshot.bounds, to: bitmap)
            try bitmap.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: picture))
        }
    }

    @Test("Flow's marks are not taken for a feature's: no feature's dot or note is made of them")
    func notAFeatures() {
        let listed: JSONValue = .object([
            "revision": .number(2),
            "marks": .array([
                .object(["owner": .string("lint"), "line": .number(0), "note": .string("hmm"), "color": .string("red")]),
                .object(["owner": .string(FlowMarks.owner), "line": .number(0), "note": .string("source 0"), "color": .string("blue")]),
                .object(["owner": .string(FlowMarks.owner), "line": .number(3), "note": .string("sink 3"), "color": .string("blue")]),
            ]),
        ])
        #expect(FeatureMark.byLine(listed) == [0: FeatureMark(color: "red", note: "hmm")])
    }
}
