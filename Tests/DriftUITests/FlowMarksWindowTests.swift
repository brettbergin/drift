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
