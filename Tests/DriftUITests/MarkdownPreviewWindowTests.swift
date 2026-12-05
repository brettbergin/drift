import AppKit
@testable import DriftCore
import Testing
@testable import DriftUI

/// View > Markdown Preview shows a Markdown file drawn beside its text,
/// keeps up with what is typed, grows with the font size, and stands
/// aside for a file that is not Markdown.
///
/// These need the packs' grammars built: `make grammars`.
@MainActor
@Suite("Markdown preview window")
struct MarkdownPreviewWindowTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private let plain = EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["Menlo"], fontSize: 14), dark: true)

    private func controller(_ text: String, like: String) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: text, like: like), theme: plain,
            contentSize: NSSize(width: 1000, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { _ in .discard }
        controller.window?.layoutIfNeeded()
        return controller
    }

    private func largest(_ text: NSAttributedString) -> CGFloat {
        var size: CGFloat = 0
        text.enumerateAttribute(.font, in: NSRange(location: 0, length: text.length)) { value, _, _ in
            size = max(size, (value as? NSFont)?.pointSize ?? 0)
        }
        return size
    }

    @Test("A Markdown file is drawn beside its text, half the room each, and keeps up with typing")
    func shows() throws {
        let controller = try controller("# Notes\n\nSome **bold** text.\n", like: "notes.md")
        #expect(!controller.isShowingMarkdownPreview)
        controller.toggleMarkdownPreview(nil)
        controller.window?.layoutIfNeeded()
        #expect(controller.isShowingMarkdownPreview)
        #expect(controller.markdownPreview.shown.string == "Notes\n\nSome bold text.")
        #expect(abs(controller.markdownPreview.frame.width - controller.grid.frame.width) <= 1)

        try controller.editorDocument.move(.documentEnd)
        _ = try controller.editorDocument.insert("\nMore.")
        controller.refresh()
        #expect(controller.markdownPreview.shown.string == "Notes\n\nSome bold text.\n\nMore.")

        controller.toggleMarkdownPreview(nil)
        controller.window?.layoutIfNeeded()
        #expect(!controller.isShowingMarkdownPreview)
        #expect(controller.grid.frame.width > 900, "the panes have the room back")
    }

    @Test("The preview grows and shrinks with the font size")
    func scales() throws {
        let controller = try controller("# Notes\n\ntext\n", like: "notes.md")
        controller.toggleMarkdownPreview(nil)
        let before = largest(controller.markdownPreview.shown)
        controller.theme = plain.withFontSize(21)
        let after = largest(controller.markdownPreview.shown)
        #expect(abs(after - before * 1.5) < 0.01)
    }

    @Test("A file that is not Markdown has no preview, and the command is off for it")
    func notMarkdown() throws {
        let controller = try controller("x = 1\n", like: "a.py")
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.toggleMarkdownPreview(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(item))
        controller.toggleMarkdownPreview(nil)
        #expect(!controller.isShowingMarkdownPreview)
    }

    @Test("The preview's text wraps inside the room it has, not past its right edge")
    func wraps() throws {
        let long = String(repeating: "word ", count: 400)
        let controller = try controller("# Notes\n\n\(long)\n", like: "notes.md")
        controller.toggleMarkdownPreview(nil)
        controller.window?.layoutIfNeeded()
        let preview = controller.markdownPreview
        #expect(preview.textWidth > 0)
        #expect(preview.textWidth <= preview.scrollWidth + 0.5, "the text is \(preview.textWidth) wide in \(preview.scrollWidth)")
        // And when the window is made wider and narrower again.
        for width in [1600.0, 700.0, 1200.0] {
            controller.window?.setContentSize(NSSize(width: width, height: 500))
            controller.window?.layoutIfNeeded()
            #expect(preview.textWidth <= preview.scrollWidth + 0.5, "at \(width), the text is \(preview.textWidth) wide in \(preview.scrollWidth)")
            #expect(preview.scrollWidth <= preview.frame.width)
        }
    }

    @Test("The preview has a header naming the file; its close mark turns the preview off")
    func header() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        controller.toggleMarkdownPreview(nil)
        controller.window?.layoutIfNeeded()
        let header = controller.markdownPreview.header
        #expect(header.items.count == 1)
        #expect(header.items.first?.title.contains("Preview") == true)
        #expect(header.frame.height == header.barHeight)
        header.onClose?(0)
        controller.window?.layoutIfNeeded()
        #expect(!controller.isShowingMarkdownPreview)
    }

    @Test("Dragging the edge between the panes and the preview makes it wider or narrower, within bounds")
    func drag() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        controller.toggleMarkdownPreview(nil)
        controller.window?.layoutIfNeeded()
        let before = controller.markdownPreview.frame.width
        let handle = controller.markdownPreviewHandle
        #expect(!handle.isHidden)
        handle.onBegin?()
        handle.onDrag?(-100)
        controller.window?.layoutIfNeeded()
        #expect(abs(controller.markdownPreview.frame.width - (before + 100)) <= 1, "dragged left, it is wider")
        handle.onBegin?()
        handle.onDrag?(5000)
        controller.window?.layoutIfNeeded()
        #expect(controller.markdownPreview.frame.width >= 100, "it does not go away when dragged past the edge")
        #expect(controller.grid.frame.width >= 100, "nor do the panes")

        controller.toggleMarkdownPreview(nil)
        controller.window?.layoutIfNeeded()
        #expect(handle.isHidden)
    }
}
