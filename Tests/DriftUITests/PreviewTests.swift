import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The space-bar preview: a file's text in drift's own colors, which
/// can be read, scrolled, selected, and copied, and not changed; and a
/// button that hands the file to Quick Edit.
@MainActor
@Suite("Preview")
struct PreviewTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)

    /// A session that knows the repository's language packs.
    private func session() throws -> EngineSession {
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let session = try EngineSession()
        _ = try session.configureSyntax(
            packs: root.appendingPathComponent("packs"), grammars: root.appendingPathComponent("build/grammars")
        )
        return session
    }

    private func theme() -> EditorTheme {
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.caret = .white
        theme.lineNumber = .clear
        theme.currentLineNumber = .clear
        theme.syntax = Array(repeating: NSColor.white, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        return theme
    }

    private func editor(_ text: String) throws -> (EditorView, NSPasteboard) {
        let document = try EditorDocument.untitled(in: EngineSession(), text: text)
        let pasteboard = NSPasteboard(name: .init("drift-preview-\(UUID().uuidString)"))
        let view = EditorView(document: document, theme: theme(), pasteboard: pasteboard)
        view.frame = NSRect(x: 0, y: 0, width: 600, height: 300)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        window.makeFirstResponder(view)
        view.documentDidChangeElsewhere()
        return (view, pasteboard)
    }

    private func text(_ view: EditorView) throws -> String {
        try view.document.text(in: TextRange(start: 0, end: 100_000))
    }

    /// A file in a folder of its own, and the folder to keep.
    private func file(_ name: String, _ bytes: Data) throws -> (URL, TestFolder) {
        let folder = try TestFolder([:])
        let url = URL(fileURLWithPath: folder.path).appendingPathComponent(name)
        try bytes.write(to: url)
        return (url, folder)
    }

    private func preview(in window: NSSize = NSSize(width: 700, height: 420)) throws -> FilePreviewView {
        _ = NSApplication.shared
        let view = FilePreviewView(session: try session(), theme: theme())
        view.frame = NSRect(origin: .zero, size: window)
        let host = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        host.contentView = view
        host.layoutIfNeeded()
        return view
    }

    private func lit(_ view: NSView, in area: NSRect) throws -> Int {
        let image = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: image)
        var count = 0
        let scale = CGFloat(image.pixelsWide) / image.size.width
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in Int(area.minX * scale)..<Int(area.maxX * scale) {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                if color.redComponent + color.greenComponent + color.blueComponent > 0.6 { count += 1 }
            }
        }
        return count
    }

    // MARK: A view that only shows

    @Test("A read-only view takes no typing, deleting, pasting, or undoing")
    func readOnly() throws {
        let (view, pasteboard) = try editor("one\ntwo\n")
        let revision = try view.document.info().revision
        view.isReadOnly = true
        view.insertText("x", replacementRange: noRange)
        view.insertText("y", replacementRange: NSRange(location: 0, length: 3))
        for command in ["deleteBackward:", "deleteForward:", "insertNewline:", "insertTab:", "deleteToEndOfLine:"] {
            view.doCommand(by: Selector(command))
        }
        pasteboard.clearContents()
        pasteboard.setString("pasted", forType: .string)
        view.paste(nil)
        view.cut(nil)
        view.undo(nil)
        view.redo(nil)
        view.toggleComment(nil)
        view.setMarkedText("z", selectedRange: NSRange(location: 1, length: 0), replacementRange: noRange)
        #expect(try text(view) == "one\ntwo\n")
        #expect(try view.document.info().revision == revision, "nothing was even tried")
    }

    @Test("A read-only view still moves, selects, copies, and folds")
    func readOnlyStillReads() throws {
        let (view, pasteboard) = try editor("one\n  two\nthree\n")
        view.isReadOnly = true
        view.doCommand(by: #selector(NSResponder.moveDown(_:)))
        #expect(view.caret.line == 1)
        view.doCommand(by: #selector(NSResponder.moveToEndOfLineAndModifySelection(_:)))
        pasteboard.clearContents()
        view.copy(nil)
        #expect(pasteboard.string(forType: .string) == "  two")
        view.cut(nil)
        #expect(try text(view) == "one\n  two\nthree\n", "and cutting is only copying")
        try view.document.setCursor(TextPosition(line: 0, column: 0))
        view.documentDidChangeElsewhere()
        view.fold(nil)
        #expect(view.document.state?.folds.hidden == [1...1])
    }

    @Test("A read-only view draws no caret")
    func noCaret() throws {
        // An empty first line: all there is on it is the caret.
        let (view, _) = try editor("\nabc\n")
        let firstRow = NSRect(x: view.textOrigin.x - 2, y: view.textOrigin.y, width: 12, height: view.lineHeight)
        #expect(try lit(view, in: firstRow) > 4, "an editor shows where it will type")
        view.isReadOnly = true
        #expect(try lit(view, in: firstRow) == 0)
    }

    // MARK: The preview

    @Test("A file is shown in its language, read-only, under its name")
    func showing() throws {
        let (url, folder) = try file("main.rs", Data("fn main() {\n    let x = 1;\n}\n".utf8))
        let view = try preview()
        try view.show(FilePreview(contentsOf: url), of: url)
        let editor = try #require(view.editor)
        #expect(editor.isReadOnly)
        #expect(try text(editor) == "fn main() {\n    let x = 1;\n}\n")
        #expect(try editor.document.info().language == "rust")
        #expect(try editor.document.info().path == nil, "the engine was handed text, and read no file")
        #expect(view.title.stringValue == "main.rs")
        #expect(view.note.stringValue == "")
        #expect(editor.frame.width == view.bounds.width)
        #expect(editor.frame.height > 300)
        _ = folder
    }

    @Test("The start of a large file is shown, with a note saying so")
    func truncated() throws {
        let lines = (0..<1000).map { String(format: "line %04d\n", $0) }.joined()
        let (url, folder) = try file("big.txt", Data(lines.utf8))
        let view = try preview()
        try view.show(FilePreview(contentsOf: url, limit: 105), of: url)
        #expect(try text(view.editor!).hasSuffix("line 0009\n"))
        #expect(view.note.stringValue == "The first 100 bytes of 10,000")
        _ = folder
    }

    @Test("A file that is not text shows a line saying so, and no text")
    func binary() throws {
        let (url, folder) = try file("data.bin", Data([0x50, 0x4B, 0, 0, 3, 4]))
        let view = try preview()
        try view.show(FilePreview(contentsOf: url), of: url)
        #expect(view.editor == nil)
        #expect(view.note.stringValue == "Not text: 6 bytes")
        _ = folder
    }

    @Test("Showing another file lets go of the first")
    func another() throws {
        let (one, first) = try file("a.py", Data("x = 1\n".utf8))
        let (two, second) = try file("b.md", Data("# two\n".utf8))
        let view = try preview()
        try view.show(FilePreview(contentsOf: one), of: one)
        let old = try #require(view.editor).document
        try view.show(FilePreview(contentsOf: two), of: two)
        #expect(try view.editor?.document.info().language == "markdown")
        #expect(view.title.stringValue == "b.md")
        #expect(throws: EngineError.self) { try old.info() }
        #expect(view.subviews.filter { $0 is EditorView }.count == 1)
        _ = (first, second)
    }

    @Test("The Edit button is there only while drift can answer it, and says which file")
    func editButton() throws {
        let (url, folder) = try file("main.rs", Data("fn main() {}\n".utf8))
        let view = try preview()
        try view.show(FilePreview(contentsOf: url), of: url)
        #expect(view.editButton.isHidden, "nobody has said drift is there")
        var asked: [URL] = []
        view.onEdit = { asked.append($0) }
        view.canEdit = true
        #expect(!view.editButton.isHidden)
        view.editButton.performClick(nil)
        #expect(asked == [url])
        view.canEdit = false
        #expect(view.editButton.isHidden)
        _ = folder
    }

    @Test("How long a preview takes can be measured: the first time, and again")
    func measuring() throws {
        let source = (0..<400).map { "def f\($0)(x):\n    return x + \($0)\n" }.joined()
        let (url, folder) = try file("measured.py", Data(source.utf8))
        let report = try PreviewBenchmark.measure(url: url, session: try session(), theme: theme(), runs: 5)
        #expect(report.kind == "preview")
        #expect(report.file == "measured.py")
        #expect(report.bytes == source.utf8.count)
        #expect(report.firstMs > 0)
        #expect(report.again.count == 5)
        #expect(report.again.min > 0)
        #expect(report.language == "python", "it measured a preview in the file's language")
        _ = folder
    }

    @Test("A file that is not text has nothing to edit")
    func editButtonForBinary() throws {
        let (url, folder) = try file("data.bin", Data([0, 1, 2]))
        let view = try preview()
        view.canEdit = true
        try view.show(FilePreview(contentsOf: url), of: url)
        #expect(view.editButton.isHidden)
        _ = folder
    }
}
