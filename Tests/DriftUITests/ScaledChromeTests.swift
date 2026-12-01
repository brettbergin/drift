import AppKit
@testable import DriftCore
import Testing
@testable import DriftUI

/// View > Increase and Decrease Font Size make the side of a window and
/// its tabs bigger and smaller with the editor's text, by as much: the
/// tree and every panel that takes its place, and the tab bar. The find
/// bar and the status line keep their sizes.
@MainActor
@Suite("The side and the tabs grow with the text")
struct ScaledChromeTests {
    /// A look at 14 points, and the same look at 21: half again as big.
    private let plain = EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["Menlo"], fontSize: 14), dark: true)
    private var big: EditorTheme { plain.withFontSize(21) }

    private func middle(_ rect: CGRect) -> CGPoint {
        CGPoint(x: rect.midX, y: rect.midY)
    }

    private func controller(width: CGFloat = 900) throws -> (EditorWindowController, EngineSession) {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), theme: plain, contentSize: NSSize(width: width, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        return (controller, session)
    }

    private func window(on folder: TestFolder) throws -> EditorWindowController {
        let (controller, session) = try controller()
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()
        return controller
    }

    @Test("A look at a bigger font size draws the side and the tabs bigger by as much")
    func scale() {
        #expect(plain.scale == 1)
        #expect(EditorTheme.standard.scale == 1)
        #expect(big.scale == 1.5)
        #expect(plain.withFontSize(7).scale == 0.5)
        #expect(big.withFontSize(14).scale == 1, "back to the config's size is back to as it was")
        #expect(big.withFontSize(28).scale == 2, "a size is from the config's, whatever the look was at")

        #expect(plain.mono(12).pointSize == 12)
        #expect(big.mono(12).pointSize == 18)
        #expect(big.mono(11, weight: .medium).pointSize == 16.5)
        #expect(plain.scaled(22) == 22)
        #expect(big.scaled(22) == 33)
        #expect(big.scaled(15) == 23, "a length is a whole number of points: 22.5 is drawn as 23")

        // For what does not grow: the editor's text is as it was.
        let still = big.unscaled
        #expect(still.scale == 1)
        #expect(still.font.pointSize == 21)
        #expect(still.mono(12).pointSize == 12)
    }

    @Test("The tree is wider, its rows taller and its names bigger, and a click finds the row drawn there")
    func tree() throws {
        let folder = try TestFolder([
            "docs/notes.md": "# notes\n", "src/main.rs": "fn main() {}\n", "src/lib.rs": "pub fn lib() {}\n", "Makefile": "all:\n",
        ])
        let controller = try window(on: folder)
        #expect(controller.sidebar.frame.width == 240)
        #expect(controller.fileTree.rowFrame(1).height == 22)
        #expect(controller.fileTree.nameFont.pointSize == 12)

        controller.theme = big
        controller.window?.layoutIfNeeded()
        let tree = controller.fileTree
        #expect(controller.sidebar.frame.width == 360)
        #expect(controller.grid.frame.minX >= 360, "the panes give the side its room")
        #expect(tree.rowFrame(0) == CGRect(x: 0, y: 9, width: tree.bounds.width, height: 33))
        #expect(tree.rowFrame(2).minY == CGFloat(9 + 66))
        #expect(tree.nameFont.pointSize == 18)
        #expect(tree.frame.height >= CGFloat(tree.tree.rows.count) * 33)

        // Where "src" is drawn now, which at the usual size is where the
        // row after it was: a file, which a click would open.
        #expect(tree.tree.rows.map(\.entry.name) == ["docs", "src", "Makefile"])
        tree.click(at: middle(tree.rowFrame(1)))
        #expect(tree.tree.rows.map(\.entry.name) == ["docs", "src", "lib.rs", "main.rs", "Makefile"])
        #expect(controller.tabs.count == 1, "no file was opened")

        controller.theme = plain
        controller.window?.layoutIfNeeded()
        #expect(controller.sidebar.frame.width == 240)
        #expect(tree.rowFrame(1).height == 22)
        #expect(tree.nameFont.pointSize == 12)
    }

    @Test("The tab bar is taller, its tabs wider, their names and close marks bigger, and the panes give it the room")
    func tabs() throws {
        let (controller, session) = try controller(width: 900)
        controller.open(try EditorDocument.untitled(in: session))
        let window = try #require(controller.window)
        window.layoutIfNeeded()
        let before = controller.grid.frame.height + controller.tabBar.frame.height

        controller.theme = big
        window.layoutIfNeeded()
        let bar = controller.tabBar
        #expect(bar.barHeight == 42)
        #expect(bar.frame.height == 42)
        #expect(controller.grid.frame.height == before - 42)
        let frames = bar.tabFrames()
        try #require(frames.count == 2)
        #expect(frames.allSatisfy { $0.width == 270 }, "\(frames)")
        #expect(frames[0].minX == 12)
        #expect(bar.closeFrame(0).size == CGSize(width: 24, height: 24))
        #expect(bar.titleFont(for: bar.items[0]).pointSize == 17.25)
        // A click on the first tab, where it is now drawn, shows it.
        bar.click(at: CGPoint(x: frames[0].minX + 30, y: frames[0].midY))
        #expect(controller.editorDocument.id == controller.tabs[0].id)

        controller.theme = plain
        window.layoutIfNeeded()
        #expect(bar.frame.height == 28)
        #expect(controller.grid.frame.height == before - 28)
        #expect(bar.tabFrames().allSatisfy { $0.width == 180 })
        #expect(bar.titleFont(for: bar.items[0]).pointSize == 11.5)
    }

    @Test("The search panel grows: wider, its fields, buttons, words, and rows")
    func search() throws {
        let folder = try TestFolder(["a.txt": "one\n"])
        let controller = try window(on: folder)
        controller.theme = big
        controller.showFindInFiles(nil)
        controller.window?.layoutIfNeeded()
        let panel = controller.searchPanel
        #expect(panel.frame.width == 510)
        #expect(controller.grid.frame.minX >= 510)
        #expect(panel.field.font?.pointSize == 18)
        #expect(panel.filesField.font?.pointSize == 18)
        #expect(panel.caseButton.intrinsicContentSize.height == 30)
        #expect(panel.summaryLabel.font?.pointSize == 16.5)
        #expect(panel.list.rowFrame(1) == CGRect(x: 0, y: 6 + 30, width: panel.list.bounds.width, height: 30))
    }

    @Test("The changes panel grows: its field, button, words, and lines")
    func changes() {
        let panel = ChangesPanelView(theme: plain)
        panel.theme = big
        #expect(panel.messageField.font?.pointSize == 18)
        #expect(panel.commitButton.intrinsicContentSize.height == 30)
        #expect(panel.summaryLabel.font?.pointSize == 16.5)
        #expect(panel.list.lineFrame(1) == CGRect(x: 0, y: 6 + 33, width: panel.list.bounds.width, height: 33))
    }

    @Test("The flow panel grows: its words and rows")
    func flows() {
        let panel = FlowPanelView(theme: plain)
        panel.theme = big
        #expect(panel.summaryLabel.font?.pointSize == 16.5)
        #expect(panel.list.pathRowHeight == 60)
        #expect(panel.list.stepRowHeight == 81)
    }

    @Test("A feature's panel grows: its title and rows")
    func feature() {
        let panel = FeaturePanelView(theme: plain)
        panel.show(Features.Panel(
            id: "todo.list", title: "Todo", feature: "todo", kind: .list,
            items: [Features.Item(id: "a", title: "A", detail: ""), Features.Item(id: "b", title: "B", detail: "")]
        ))
        panel.theme = big
        #expect(panel.titleLabel.font?.pointSize == 16.5)
        #expect(panel.list.lineFrame(1) == CGRect(x: 0, y: 6 + 36, width: panel.list.bounds.width, height: 36))
    }

    @Test("The find bar keeps its size, and so does the status line")
    func findBarStays() throws {
        let (controller, _) = try controller()
        controller.showFind(nil)
        controller.window?.layoutIfNeeded()
        let height = controller.findBar.frame.height
        let status = controller.statusFrame.height
        controller.theme = big
        controller.window?.layoutIfNeeded()
        #expect(controller.findBar.theme.scale == 1)
        #expect(controller.findBar.frame.height == height)
        #expect(controller.statusFrame.height == status)
        #expect(controller.editor.theme.font.pointSize == 21, "the text itself is bigger")
    }
}
