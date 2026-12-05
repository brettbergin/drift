import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// What a feature can show in a window besides a list and a text: a
/// tree, a table, and a form down the side; a status item in the
/// status line; and marks in the margin of a document.
@MainActor
@Suite("A feature's tree, table, form, status item, and marks in a window")
struct FeatureKindsWindowTests {
    private static let kit: [String: Any] = [
        "id": "kit", "title": "Kit",
        "panels": [
            ["id": "kit.tree", "title": "Tree", "kind": "tree"],
            ["id": "kit.table", "title": "Table", "kind": "table"],
            ["id": "kit.form", "title": "Form", "kind": "form"],
        ],
    ]

    /// A window on no folder, holding `text`, and a drift that listens
    /// with the window's engine behind it, wired as the app wires them.
    private func window(_ text: String = "") throws -> (EditorWindowController, WindowDrift) {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: try EngineSession(), text: text), contentSize: NSSize(width: 1000, height: 600)
        )
        controller.grid.animation = .off
        controller.usesGit = false
        controller.window?.layoutIfNeeded()
        let drift = try WindowDrift(session: controller.editorDocument.session)
        controller.control = drift.server
        drift.server.features.onChange = { [weak controller] in controller?.featuresChanged() }
        return (controller, drift)
    }

    private func key(_ characters: String, _ code: UInt16) throws -> NSEvent {
        try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
        ))
    }

    // MARK: A tree

    @Test("A tree's rows open and close by the arrows and by a click on a row's arrow, and Return chooses one")
    func tree() throws {
        let (controller, drift) = try window()
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.kit)
        try drift.ask(program, "panel.set", ["panel": "kit.tree", "items": [
            ["id": "src", "title": "src", "children": [["id": "main", "title": "main.py"], ["title": "util.py"]]],
            ["id": "readme", "title": "README"],
        ]])
        #expect(controller.showFeaturePanel(id: "kit.tree"))
        controller.window?.layoutIfNeeded()
        let list = controller.featurePanel.list
        #expect(list.shown.items.map(\.id) == ["src", "readme"], "closed until it is said to be open, or opened")
        #expect(list.arrowFrame(0).width > 0)
        #expect(list.arrowFrame(1).isEmpty, "nothing under it, no arrow")

        let (right, left) = (try key("\u{F703}", 124), try key("\u{F702}", 123))
        list.keyDown(with: right)
        #expect(list.shown.items.map(\.id) == ["src", "main", "0.1", "readme"], "a row with no id is known by its place")
        #expect(list.frame.height >= list.lineFrame(3).maxY, "as tall as its rows")
        list.keyDown(with: right)
        #expect(list.shown.selected?.id == "main")
        list.keyDown(with: try key("\r", 36))
        #expect(try drift.event(program) == ["event": "panel.chosen", "panel": "kit.tree", "item": "main"])
        list.keyDown(with: left)
        #expect(list.shown.selected?.id == "src")
        list.keyDown(with: left)
        #expect(list.shown.items.map(\.id) == ["src", "readme"])

        // A click on the arrow opens it; a click on its words only
        // selects.
        let arrow = list.arrowFrame(0)
        list.click(at: CGPoint(x: arrow.midX, y: arrow.midY))
        #expect(list.shown.items.count == 4)
        list.click(at: CGPoint(x: arrow.maxX + 30, y: arrow.midY))
        #expect(list.shown.items.count == 4)
        #expect(list.shown.selection == 0)
        #expect(try drift.hasToldNothing(program), "opening and closing are the window's own")
    }

    // MARK: A table

    @Test("A table has its columns' names above its rows, and a row is chosen as a list's is")
    func table() throws {
        let (controller, drift) = try window()
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.kit)
        try drift.ask(program, "panel.set", ["panel": "kit.table", "columns": ["Name", "Size"], "rows": [
            ["id": "a", "cells": ["a.py", "12"]], ["id": "b", "cells": ["a-much-longer-name.py"]],
        ]])
        #expect(controller.showFeaturePanel(id: "kit.table"))
        controller.window?.layoutIfNeeded()
        let list = controller.featurePanel.list
        let columns = list.columnFrames
        try #require(columns.count == 2)
        #expect(columns[0].maxX <= columns[1].minX + 0.5, "side by side")
        #expect(columns[0].width > columns[1].width, "the one with more to say is wider")
        #expect(columns[1].maxX <= list.bounds.maxX)
        #expect(list.lineFrame(0).minY >= columns[0].maxY, "the rows are under the names")
        #expect(list.shown.items.map(\.cells) == [["a.py", "12"], ["a-much-longer-name.py", ""]])

        list.click(at: CGPoint(x: 40, y: list.lineFrame(1).midY))
        list.chooseSelected()
        #expect(try drift.event(program) == ["event": "panel.chosen", "panel": "kit.table", "item": "b"])

        // A list shown after it has no columns left over.
        try drift.ask(program, "feature.register", [
            "id": "kit", "panels": [["id": "kit.list", "title": "List", "kind": "list"]],
        ])
        try drift.ask(program, "panel.set", ["panel": "kit.list", "items": [["title": "one"]]])
        #expect(controller.showFeaturePanel(id: "kit.list"))
        #expect(list.columnFrames.isEmpty)
        #expect(list.lineFrame(0).minY < columns[0].maxY, "its rows start at the top")
    }

    // MARK: A form

    @Test("A form has a control for each field, and its button tells the feature what they hold")
    func form() throws {
        let (controller, drift) = try window()
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.kit)
        let fields: [[String: Any]] = [
            ["id": "name", "label": "Name", "value": "x"],
            ["id": "loud", "label": "Loud", "kind": "check"],
            ["id": "size", "label": "Size", "kind": "choice", "options": ["small", "large"]],
        ]
        try drift.ask(program, "panel.set", ["panel": "kit.form", "submit": "Save", "fields": fields])
        #expect(controller.showFeaturePanel(id: "kit.form"))
        controller.window?.layoutIfNeeded()
        let list = controller.featurePanel.list
        let name = try #require(list.control(for: "name") as? NSTextField)
        let loud = try #require(list.control(for: "loud") as? NSButton)
        let size = try #require(list.control(for: "size") as? NSPopUpButton)
        let button = try #require(list.submitButton)
        #expect(name.stringValue == "x")
        #expect(loud.state == .off)
        #expect(size.itemTitles == ["small", "large"])
        #expect(size.titleOfSelectedItem == "small")
        #expect(button.title == "Save")
        // One under another, in the panel, the button last.
        let frames = [name.frame, loud.frame, size.frame, button.frame]
        #expect(zip(frames, frames.dropFirst()).allSatisfy { $0.maxY <= $1.minY })
        #expect(frames.allSatisfy { $0.minX >= 0 && $0.maxX <= list.bounds.maxX && $0.width > 0 })
        #expect(list.frame.height >= button.frame.maxY)
        #expect(controller.window?.firstResponder === name || (controller.window?.firstResponder as? NSView)?.isDescendant(of: name) == true,
                "a person who asks for a form is typing in its first field")

        // As a person fills it in.
        name.stringValue = "typed"
        list.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: name))
        loud.performClick(nil)
        size.selectItem(withTitle: "large")
        _ = size.sendAction(size.action, to: size.target)
        #expect(try drift.hasToldNothing(program), "nothing is told until the button is pressed")

        // The feature says the form again, as it was: what was typed stays.
        try drift.ask(program, "panel.set", ["panel": "kit.form", "submit": "Save", "fields": fields])
        #expect(try #require(list.control(for: "name") as? NSTextField) === name, "the same field, for whoever is typing in it")
        #expect(name.stringValue == "typed")

        button.performClick(nil)
        let told = try drift.told(program)
        #expect(told["event"] as? String == "panel.submitted")
        #expect(told["panel"] as? String == "kit.form")
        let values = try #require(told["values"] as? [String: Any])
        #expect(values["name"] as? String == "typed")
        #expect(values["loud"] as? Bool == true)
        #expect(values["size"] as? String == "large")

        // Another panel in its place takes the fields away.
        #expect(controller.showFeaturePanel(id: "kit.tree"))
        #expect(list.controls.isEmpty)
        #expect(list.submitButton == nil)
        #expect(name.superview == nil)
    }

    // MARK: A status item

    @Test("What a feature's status item says is at the end of the status line, and goes with the feature")
    func status() throws {
        let (controller, drift) = try window("one\n")
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.kit)
        controller.refresh()
        let plain = controller.statusText
        try drift.ask(program, "status.set", ["feature": "kit", "text": "3 to do"])
        #expect(controller.statusText == plain + StatusLine.between + "3 to do")
        try drift.ask(program, "status.set", ["feature": "kit", "text": "4 to do\nand a second line that is not shown"])
        #expect(controller.statusText == plain + StatusLine.between + "4 to do")
        try drift.ask(program, "status.set", ["feature": "kit", "text": ""])
        #expect(controller.statusText == plain)

        try drift.ask(program, "status.set", ["feature": "kit", "text": "here"])
        #expect(controller.statusText.hasSuffix("here"))
        program.close()
        drift.wait("its status item going") { controller.statusText == plain }
    }

    // MARK: Marks

    @Test("A feature's marks are in the margin of the lines it marked, follow the text as it is edited, and go with the feature")
    func marks() throws {
        let (controller, drift) = try window("one\ntwo\nthree\n")
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.kit)
        let doc = Int(controller.editorDocument.id)
        try drift.ask(program, "marks.set", ["feature": "kit", "doc": doc, "marks": [
            ["line": 1, "note": "look here", "color": "red"], ["line": 2],
        ]])
        // The app tells its windows whenever a program has asked the
        // engine something.
        controller.engineWasAskedFromOutside()
        let editor = controller.editor
        #expect(editor.featureMarks == [1: FeatureMark(color: "red", note: "look here"), 2: FeatureMark(color: "blue", note: "")])

        // The pointer, in the margin of a marked line, is told its note.
        let second = editor.rect(of: TextPosition(line: 1, column: 0))
        #expect(editor.markNote(at: NSPoint(x: 8, y: second.midY)) == "look here")
        #expect(editor.markNote(at: NSPoint(x: second.minX + 20, y: second.midY)) == nil, "not over the text")
        let first = editor.rect(of: TextPosition(line: 0, column: 0))
        #expect(editor.markNote(at: NSPoint(x: 8, y: first.midY)) == nil, "not on a line with no mark")
        let third = editor.rect(of: TextPosition(line: 2, column: 0))
        #expect(editor.markNote(at: NSPoint(x: 8, y: third.midY)) == nil, "a mark with no note says nothing")

        // A line typed above them: they are a line further down.
        controller.window?.makeFirstResponder(editor)
        editor.insertText("zero\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(editor.featureMarks.keys.sorted() == [2, 3])
        #expect(editor.featureMarks[2]?.note == "look here")

        // Its program goes, and its marks with it.
        program.close()
        drift.wait("its marks going") {
            controller.engineWasAskedFromOutside()
            return editor.featureMarks.isEmpty
        }
    }

    @Test("The engine is asked to list a document's marks only when they have moved")
    func marksAskedForWhenMoved() throws {
        let (controller, drift) = try window("one\ntwo\nthree\n")
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.kit)
        let doc = Int(controller.editorDocument.id)
        try drift.ask(program, "marks.set", ["feature": "kit", "doc": doc, "marks": [["line": 1, "note": "two"]]])
        controller.engineWasAskedFromOutside()
        let editor = controller.editor
        #expect(editor.featureMarks == [1: FeatureMark(color: "blue", note: "two")])

        // Typed on a line with no mark, with no line made: no mark has
        // moved, and the engine is not asked where they are.
        controller.window?.makeFirstResponder(editor)
        let asked = controller.featureMarksListed
        editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        editor.insertText("y", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.refresh()
        #expect(controller.featureMarksListed == asked, "nothing moved, nothing asked")
        #expect(editor.featureMarks == [1: FeatureMark(color: "blue", note: "two")])

        // A line made above it: it has moved, and is asked for once.
        editor.insertText("\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(controller.featureMarksListed == asked + 1)
        #expect(editor.featureMarks == [2: FeatureMark(color: "blue", note: "two")])

        // The feature sets others: they are asked for.
        try drift.ask(program, "marks.set", ["feature": "kit", "doc": doc, "marks": [["line": 0, "color": "red"]]])
        controller.engineWasAskedFromOutside()
        #expect(editor.featureMarks == [0: FeatureMark(color: "red", note: "")])
    }

    @Test("A file read again keeps its marks on their text, the window shows where they are now, and the feature is told")
    func marksAfterReload() throws {
        let folder = URL(fileURLWithPath: "/tmp/drift-marks-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("a.txt")
        try Data("one\ntwo\nthree\nfour\nfive\nsix\n".utf8).write(to: file)
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.open(path: file.path, in: try EngineSession()), contentSize: NSSize(width: 1000, height: 600)
        )
        controller.grid.animation = .off
        controller.usesGit = false
        controller.window?.layoutIfNeeded()
        let drift = try WindowDrift(session: controller.editorDocument.session)
        controller.control = drift.server
        drift.server.features.onChange = { [weak controller] in controller?.featuresChanged() }

        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.kit)
        let doc = Int(controller.editorDocument.id)
        try drift.ask(program, "marks.set", ["feature": "kit", "doc": doc, "marks": [
            ["line": 1, "note": "two", "color": "red"], ["line": 5, "note": "six"],
        ]])
        controller.engineWasAskedFromOutside()
        #expect(controller.editor.featureMarks.keys.sorted() == [1, 5])

        // The file changes on disk: a line above, and "six" and its
        // line gone.
        try Data("zero\none\ntwo\n".utf8).write(to: file)
        controller.revertDocumentToSaved(nil)
        #expect(controller.editor.featureMarks == [2: FeatureMark(color: "red", note: "two")], "on its text, where that is now")

        // The feature is told what its marks there are now, so that it
        // can set again what went.
        let told = try drift.told(program)
        #expect(told["event"] as? String == "marks.changed")
        #expect(told["feature"] as? String == "kit")
        #expect(told["doc"] as? Int == doc)
        #expect((told["path"] as? String)?.hasSuffix("/a.txt") == true)
        let marks = try #require(told["marks"] as? [[String: Any]])
        #expect(marks.count == 1)
        #expect(marks.first?["line"] as? Int == 2)
        #expect(marks.first?["note"] as? String == "two")
        #expect(marks.first?["color"] as? String == "red")

        // A program with no marks there is told nothing.
        let other = try drift.client()
        try drift.ask(other, "feature.register", ["id": "other"])
        controller.revertDocumentToSaved(nil)
        #expect(try drift.hasToldNothing(other))
    }

    @Test("Two features' marks of one line are one dot, and both notes")
    func marksTogether() {
        let listed: JSONValue = .object(["marks": .array([
            .object(["owner": .string("a"), "line": .number(4), "note": .string("first"), "color": .string("green")]),
            .object(["owner": .string("b"), "line": .number(4), "note": .string("second"), "color": .string("red")]),
            .object(["owner": .string("b"), "line": .number(7), "note": .string(""), "color": .string("red")]),
        ])])
        #expect(FeatureMark.byLine(listed) == [
            4: FeatureMark(color: "green", note: "first\nsecond"), 7: FeatureMark(color: "red", note: ""),
        ])
    }
}
