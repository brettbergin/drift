import AppKit
@testable import DriftCore
import Testing
@testable import DriftUI

/// Toggle Markdown Preview opens a tab that draws a Markdown file as what
/// it says, in the pane on the file's right. The preview is of that one
/// file, keeps up with what is typed in it, closes with it, and moves
/// between panes, into and out of split screen, and to another window as
/// any tab does.
///
/// These need the packs' grammars built: `make grammars`.
@MainActor
@Suite("Markdown preview window")
struct MarkdownPreviewWindowTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private let plain = EditorTheme(appearance: Appearance(fontFamilies: ["Menlo"], fontSize: 14), dark: true)

    private func session() throws -> EngineSession {
        _ = NSApplication.shared
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        return session
    }

    private func controller(_ text: String, like: String, in session: EngineSession? = nil) throws -> EditorWindowController {
        let session = try session ?? self.session()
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

    /// The pane that shows `preview`.
    private func pane(of preview: MarkdownPreviewTab, in controller: EditorWindowController) throws -> PaneLayout.Pane {
        try #require(controller.grid.pane(of: preview.view), "no pane shows the preview")
    }

    /// The titles of the tabs each pane holds, in reading order.
    private func held(_ controller: EditorWindowController) -> [[String]] {
        controller.grid.arrangement.panes.map { pane in controller.items(in: pane).map(\.title) }
    }

    /// Chooses `title` from the menu of the tab titled `tab`, on the bar
    /// over the pane that holds it.
    private func choose(_ title: String, tab: String, in controller: EditorWindowController) throws {
        let pane = try #require(controller.grid.arrangement.panes.first { pane in
            controller.items(in: pane).contains { $0.title == tab }
        })
        let index = try #require(controller.barTabs(pane).firstIndex { $0.title == tab })
        let menu = try #require(controller.tabMenu(for: index, in: pane))
        let item = try #require(menu.item(withTitle: title), "no \(title)")
        #expect(item.isEnabled, "\(title) can be chosen")
        menu.performActionForItem(at: menu.index(of: item))
        controller.window?.layoutIfNeeded()
    }

    @Test("The key opens a tab on the right that draws the file, and the file keeps the keyboard; again, it closes")
    func toggle() throws {
        let controller = try controller("# Notes\n\nSome **bold** text.\n", like: "notes.md")
        let source = controller.currentTab
        controller.toggleMarkdownPreview(nil)
        controller.window?.layoutIfNeeded()
        let preview = try #require(controller.markdownPreview(of: source))
        #expect(preview.title == "Preview: untitled")
        #expect(preview.view.shown.string == "Notes\n\nSome bold text.")
        let panes = controller.grid.arrangement.panes
        #expect(panes.count == 2, "a pane made for it")
        #expect(try pane(of: preview, in: controller) == panes[1], "on the right")
        #expect(preview.view.frame.minX > controller.editor.frame.maxX)
        #expect(controller.keyPane == panes[0] && controller.editor.document.id == source.id, "the file keeps the keyboard")
        #expect(held(controller) == [["untitled"], ["Preview: untitled"]])
        #expect(controller.paneBars[panes[1]]?.items.map(\.title) == ["Preview: untitled"], "under a tab of its own")

        controller.toggleMarkdownPreview(nil)
        controller.window?.layoutIfNeeded()
        #expect(controller.markdownPreviews.isEmpty)
        #expect(controller.grid.arrangement.panes.count == 1, "its pane, left with nothing, closed")
        #expect(controller.strip.count == 1)
    }

    @Test("A pane already on the right takes the preview, beside what it holds")
    func intoNeighbor() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        let left = controller.keyPane
        controller.splitRight(nil)
        let right = controller.keyPane
        #expect(right != left)
        controller.focusPaneLeft(nil)
        #expect(controller.keyPane == left)
        controller.toggleMarkdownPreview(nil)
        #expect(controller.focusedPreview == nil, "the file keeps the keyboard")
        let preview = try #require(controller.markdownPreviews.first)
        #expect(controller.grid.arrangement.panes.count == 2, "no pane is made")
        #expect(try pane(of: preview, in: controller) == right)
        #expect(controller.items(in: right).map(\.title) == ["untitled", "Preview: untitled"])
    }

    @Test("The preview keeps up with typing, saved or not, and grows with the font size")
    func follows() throws {
        let controller = try controller("# Notes\n\ntext\n", like: "notes.md")
        let preview = try #require(controller.openMarkdownPreview(of: controller.currentTab))
        try controller.editorDocument.move(.documentEnd)
        _ = try controller.editorDocument.insert("\nMore.")
        controller.refresh()
        #expect(preview.view.shown.string == "Notes\n\ntext\n\nMore.")

        let before = largest(preview.view.shown)
        controller.theme = plain.withFontSize(21)
        #expect(abs(largest(preview.view.shown) - before * 1.5) < 0.01)
    }

    @Test("A preview is of its own file, whichever file has the keyboard")
    func tiedToSource() throws {
        let session = try session()
        let controller = try controller("# One\n", like: "one.md", in: session)
        let one = controller.currentTab
        let preview = try #require(controller.openMarkdownPreview(of: one))
        let two = controller.open(try EditorDocument.untitled(in: session, text: "# Two\n", like: "two.md"))
        controller.refresh()
        #expect(controller.currentTab === two)
        #expect(preview.view.shown.string == "One", "still the first file")
        #expect(controller.markdownPreview(of: two) == nil)

        // The second file gets one of its own, beside the first's.
        controller.toggleMarkdownPreview(nil)
        let second = try #require(controller.markdownPreview(of: two))
        #expect(second !== preview)
        #expect(second.view.shown.string == "Two")
        #expect(controller.markdownPreviews.count == 2)
    }

    @Test("In a preview, the key and Close Tab close that preview, not its file")
    func closeFromPreview() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        let source = controller.currentTab
        let preview = try #require(controller.openMarkdownPreview(of: source))
        controller.select(preview)
        #expect(controller.focusedPreview === preview)
        #expect(controller.window?.firstResponder === preview.view.textView, "its text has the keyboard")
        #expect(controller.currentTab === source, "what acts on a file acts on the preview's")
        #expect(controller.window?.title == "Preview: untitled")
        controller.toggleMarkdownPreview(nil)
        #expect(controller.markdownPreviews.isEmpty)
        #expect(controller.tabs.map(\.id) == [source.id])

        let again = try #require(controller.openMarkdownPreview(of: source))
        controller.select(again)
        controller.closeTab(nil)
        #expect(controller.markdownPreviews.isEmpty)
        #expect(controller.tabs.map(\.id) == [source.id], "the file stays")
        #expect(controller.editor.document.id == source.id)
    }

    @Test("Closing a file's tab closes its preview")
    func closesWithSource() throws {
        let session = try session()
        let controller = try controller("# One\n", like: "one.md", in: session)
        let one = controller.currentTab
        controller.open(try EditorDocument.untitled(in: session, text: "# Two\n", like: "two.md"))
        controller.select(one)
        controller.toggleMarkdownPreview(nil)
        #expect(controller.markdownPreviews.count == 1)
        #expect(controller.close(one))
        controller.window?.layoutIfNeeded()
        #expect(controller.markdownPreviews.isEmpty)
        #expect(controller.strip.count == 1)
        #expect(controller.grid.arrangement.panes.count == 1, "and the pane it was alone in")
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 5)) == "# Two")
    }

    @Test("A preview exits split screen into the first pane and goes back, with the keyboard, like any tab")
    func splitScreen() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        controller.toggleMarkdownPreview(nil)
        let preview = try #require(controller.markdownPreviews.first)
        #expect(held(controller) == [["untitled"], ["Preview: untitled"]])

        try choose("Exit Split Screen", tab: "Preview: untitled", in: controller)
        #expect(held(controller) == [["untitled", "Preview: untitled"]], "into the first pane; its own closed")
        #expect(controller.grid.view(for: controller.firstPane) === preview.view, "shown there")
        #expect(controller.focusedPreview === preview, "with the keyboard")
        #expect(!controller.tabBar.isHidden && controller.tabBar.items.map(\.title) == ["untitled", "Preview: untitled"])
        #expect(controller.tabBar.items[1].isCurrent)

        try choose("Add to Split Screen", tab: "Preview: untitled", in: controller)
        #expect(held(controller) == [["untitled"], ["Preview: untitled"]], "out again, into a pane of its own")
        #expect(try pane(of: preview, in: controller) == controller.grid.arrangement.panes[1])
        #expect(controller.focusedPreview === preview)
        #expect(controller.grid.view(for: controller.firstPane) is EditorView, "the file shows in the first pane again")
    }

    @Test("A preview is dragged from one pane to another, and the pane it leaves closes if empty")
    func dragsBetweenPanes() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        let left = controller.keyPane
        controller.splitDown(nil)
        let below = controller.keyPane
        controller.focusPaneUp(nil)
        controller.toggleMarkdownPreview(nil)
        let preview = try #require(controller.markdownPreviews.first)
        let right = try pane(of: preview, in: controller)
        #expect(controller.grid.arrangement.panes.count == 3)

        // Dropped on the pane below.
        #expect(controller.move(preview, from: right, to: below) === preview.view)
        controller.window?.layoutIfNeeded()
        #expect(controller.grid.arrangement.panes.count == 2, "the pane it was alone in closed")
        #expect(try pane(of: preview, in: controller) == below)
        #expect(controller.items(in: below).map(\.title) == ["untitled", "Preview: untitled"])
        #expect(controller.focusedPreview === preview)

        // And back up, where the file is.
        controller.move(preview, from: below, to: left)
        #expect(try pane(of: preview, in: controller) == left)
        #expect(controller.grid.view(for: below) is EditorView, "the pane below shows its file again")
        #expect(controller.items(in: left).map(\.title) == ["untitled", "Preview: untitled"])
    }

    @Test("A pane that shows a preview splits onto the preview's file")
    func splitFromPreview() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        let source = controller.currentTab
        let preview = try #require(controller.openMarkdownPreview(of: source))
        controller.select(preview)
        let split = try #require(controller.split(toward: .down))
        #expect(split.document.id == source.id)
        #expect(controller.grid.arrangement.panes.count == 3)
        #expect(controller.editor === split)
    }

    @Test("A file moved to another window takes its preview, made beside it there")
    func toAnotherWindow() throws {
        let session = try session()
        let controller = try controller("# One\n", like: "one.md", in: session)
        let one = controller.currentTab
        controller.open(try EditorDocument.untitled(in: session, text: "# Two\n", like: "two.md"))
        let other = try self.controller("other\n", like: "other.txt", in: session)
        controller.select(one)
        let preview = try #require(controller.openMarkdownPreview(of: one))
        // The preview is dragged: its file goes, and the preview with it.
        controller.move(item: preview, to: other, at: 1)
        #expect(controller.markdownPreviews.isEmpty)
        #expect(!controller.tabs.contains { $0 === one })
        let there = try #require(other.markdownPreview(of: one))
        #expect(other.focusedPreview === there, "shown there, with the keyboard")
        #expect(there.view.shown.string == "One")
        #expect(other.tabs.contains { $0 === one })
        other.window?.close()
        controller.window?.close()
    }

    @Test("A session keeps no preview: its pane is left out of the layout it records")
    func notInSession() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        controller.toggleMarkdownPreview(nil)
        #expect(controller.grid.arrangement.panes.count == 2)
        let saved = try #require(controller.sessionWindow())
        #expect(saved.split == nil, "one pane, on the file")
        #expect(saved.tabs.isEmpty)
    }

    @Test("A file that is not Markdown has no preview, and the command is off for it")
    func notMarkdown() throws {
        let controller = try controller("x = 1\n", like: "a.py")
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.toggleMarkdownPreview(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(item))
        controller.toggleMarkdownPreview(nil)
        #expect(controller.markdownPreviews.isEmpty)
        #expect(controller.grid.arrangement.panes.count == 1)
    }

    @Test("The command is checked while the file has a preview, and while a preview has the keyboard")
    func checked() throws {
        let controller = try controller("# Notes\n", like: "notes.md")
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.toggleMarkdownPreview(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(item) && item.state == .off)
        let preview = try #require(controller.openMarkdownPreview(of: controller.currentTab))
        #expect(controller.validateMenuItem(item) && item.state == .on)
        controller.select(preview)
        #expect(controller.validateMenuItem(item) && item.state == .on)
    }

    @Test("The preview's text wraps inside the room it has, not past its right edge")
    func wraps() throws {
        let long = String(repeating: "word ", count: 400)
        let controller = try controller("# Notes\n\n\(long)\n", like: "notes.md")
        let preview = try #require(controller.openMarkdownPreview(of: controller.currentTab)).view
        controller.window?.layoutIfNeeded()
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
}
