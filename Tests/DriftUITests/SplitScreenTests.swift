import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Split screen: a tab moves, with what it shows, out of the window's
/// first pane into a pane of its own on the right, which has its own tab
/// bar; and back. While the window is split, each pane has a bar with
/// the tabs it holds, and the window's bar goes.
@MainActor
@Suite("Split screen")
struct SplitScreenTests {
    /// A window with tabs holding "one", "two", ..., showing the first.
    private func window(_ count: Int = 2) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        let names = ["one", "two", "three", "four"]
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: "one\n"), contentSize: NSSize(width: 800, height: 400)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        for name in names[1 ..< count] {
            controller.open(try EditorDocument.untitled(in: session, text: "\(name)\nsecond line\n"))
        }
        controller.select(controller.tabs[0])
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// The bar over pane number `index` in reading order: the window's
    /// while there is one pane.
    private func bar(_ controller: EditorWindowController, pane index: Int) throws -> TabBarView {
        guard controller.editors.count > 1 else { return controller.tabBar }
        let pane = controller.grid.arrangement.panes[index]
        return try #require(controller.paneBars[pane])
    }

    /// The menu a right click on tab number `tab` of pane `pane`'s bar
    /// shows.
    private func menu(_ controller: EditorWindowController, pane: Int = 0, tab: Int) throws -> NSMenu {
        let bar = try bar(controller, pane: pane)
        bar.layoutSubtreeIfNeeded()
        let frame = try #require(bar.tabFrames()[safe: tab], "no tab \(tab)")
        return try #require(bar.menu(at: CGPoint(x: frame.midX, y: frame.midY)))
    }

    private func choose(_ title: String, pane: Int = 0, tab: Int, of controller: EditorWindowController) throws {
        let menu = try menu(controller, pane: pane, tab: tab)
        let item = try #require(menu.item(withTitle: title), "no \(title)")
        #expect(item.isEnabled, "\(title) can be chosen")
        menu.performActionForItem(at: menu.index(of: item))
        controller.window?.layoutIfNeeded()
    }

    /// What each pane holds, by its text's first line.
    private func held(_ controller: EditorWindowController) -> [[String]] {
        controller.grid.arrangement.panes.map { pane in
            controller.tabs(in: pane).map { tab in
                ((try? tab.document.text(in: TextRange(start: 0, end: 100))) ?? "").components(separatedBy: "\n")[0]
            }
        }
    }

    @Test("A right click on a tab of one pane offers Add to Split Screen, and shows nothing by itself")
    func offersAdd() throws {
        let controller = try window()
        let menu = try menu(controller, tab: 1)
        #expect(menu.item(withTitle: "Add to Split Screen")?.isEnabled == true)
        #expect(menu.item(withTitle: "Exit Split Screen") == nil)
        #expect(menu.item(withTitle: "Close Tab") != nil)
        #expect(controller.currentTab === controller.tabs[0])
    }

    @Test("Add to Split Screen moves the tab to a pane on the right, with a bar of its own over each pane")
    func adding() throws {
        let controller = try window()
        try choose("Add to Split Screen", tab: 1, of: controller)
        #expect(held(controller) == [["one"], ["two"]], "the tab left the first pane's bar")
        let panes = controller.editors
        #expect(panes.map { $0.document.id } == controller.tabs.map(\.id))
        #expect(panes[0].frame.maxX < panes[1].frame.minX, "side by side")
        #expect(controller.editor === panes[1], "with the keyboard")
        #expect(controller.tabs.count == 2, "still two tabs")

        #expect(controller.tabBar.isHidden, "the window's bar goes")
        for (index, pane) in panes.enumerated() {
            let bar = try bar(controller, pane: index)
            #expect(!bar.isHidden)
            #expect(bar.frame.minX == pane.frame.minX && bar.frame.width == pane.frame.width, "over its own pane")
            #expect(bar.frame.maxY == pane.frame.minY, "right on top of it")
            #expect(bar.items.count == 1)
            #expect(bar.items[0].isCurrent)
        }
    }

    @Test("What a tab shows moves with it: the same view, its caret and all")
    func viewMoves() throws {
        let controller = try window()
        let second = controller.tabs[1]
        controller.select(second)
        try controller.editorDocument.setCursor(TextPosition(line: 1, column: 3))
        let view = controller.editor
        view.documentDidChangeElsewhere()
        #expect(view.caret == TextPosition(line: 1, column: 3))
        controller.select(controller.tabs[0])
        try choose("Add to Split Screen", tab: 1, of: controller)
        #expect(controller.editors[1] === view)
        #expect(controller.editors[1].caret == TextPosition(line: 1, column: 3))
        try choose("Exit Split Screen", pane: 1, tab: 0, of: controller)
        #expect(controller.editor === view, "and back")
        #expect(view.caret == TextPosition(line: 1, column: 3))
    }

    @Test("In a split, a tab in the split screen offers Exit Split Screen, and one in the first pane Add")
    func menusInSplit() throws {
        let controller = try window(3)
        try choose("Add to Split Screen", tab: 1, of: controller)
        let right = try menu(controller, pane: 1, tab: 0)
        #expect(right.item(withTitle: "Exit Split Screen")?.isEnabled == true)
        #expect(right.item(withTitle: "Add to Split Screen") == nil)
        let left = try menu(controller, pane: 0, tab: 0)
        #expect(left.item(withTitle: "Add to Split Screen")?.isEnabled == true)
        #expect(left.item(withTitle: "Exit Split Screen") == nil)
    }

    @Test("Adding a second tab to the split screen puts it beside the first one there, in no new pane")
    func addingAnother() throws {
        let controller = try window(3)
        try choose("Add to Split Screen", tab: 1, of: controller)
        try choose("Add to Split Screen", pane: 0, tab: 1, of: controller)
        #expect(controller.editors.count == 2)
        #expect(held(controller) == [["one"], ["two", "three"]])
        #expect(try bar(controller, pane: 1).items.map(\.isCurrent) == [false, true])
        // The first pane's only tab stays.
        #expect(try menu(controller, pane: 0, tab: 0).item(withTitle: "Add to Split Screen")?.isEnabled == false)
    }

    @Test("Exit Split Screen moves the tab back to the first pane, and a pane left with none closes")
    func exiting() throws {
        let controller = try window(3)
        try choose("Add to Split Screen", tab: 1, of: controller)
        try choose("Add to Split Screen", pane: 0, tab: 1, of: controller)
        try choose("Exit Split Screen", pane: 1, tab: 1, of: controller)
        #expect(held(controller) == [["one", "three"], ["two"]])
        #expect(controller.editor === controller.editors[0], "shown where it went, with the keyboard")
        #expect(controller.currentTab === controller.tabs[2])

        try choose("Exit Split Screen", pane: 1, tab: 0, of: controller)
        #expect(controller.editors.count == 1)
        #expect(held(controller) == [["one", "two", "three"]])
        #expect(!controller.tabBar.isHidden, "the window's bar is back")
        #expect(controller.paneBars.isEmpty)
        #expect(controller.grid.header(for: controller.grid.arrangement.panes[0]) == nil)
        #expect(controller.tabBar.items.count == 3)
    }

    @Test("A click on a tab in a pane's bar shows it there and gives that pane the keyboard")
    func clicking() throws {
        let controller = try window(3)
        try choose("Add to Split Screen", tab: 1, of: controller)
        try choose("Add to Split Screen", pane: 0, tab: 1, of: controller)
        let left = controller.editors[0]
        let right = try bar(controller, pane: 1)
        let first = right.tabFrames()[0]
        right.click(at: CGPoint(x: first.midX, y: first.midY))
        #expect(controller.editors[0] === left, "the other pane is as it was")
        #expect(controller.editor === controller.editors[1])
        #expect(controller.currentTab === controller.tabs[1])
        #expect(right.items.map(\.isCurrent) == [true, false])
    }

    @Test("Closing the split screen's last tab closes its pane")
    func closingLast() throws {
        let controller = try window(3)
        try choose("Add to Split Screen", tab: 1, of: controller)
        controller.askToSave = { _ in .discard }
        try choose("Close Tab", pane: 1, tab: 0, of: controller)
        #expect(controller.editors.count == 1)
        #expect(held(controller) == [["one", "three"]])
        #expect(!controller.tabBar.isHidden)
    }

    @Test("Next Tab goes round the tabs of the pane with the keyboard")
    func stepping() throws {
        let controller = try window(4)
        try choose("Add to Split Screen", tab: 1, of: controller)
        try choose("Add to Split Screen", pane: 0, tab: 1, of: controller)
        // The split screen holds two and three, and has the keyboard.
        controller.selectNextTab(nil)
        #expect(controller.currentTab === controller.tabs[1])
        controller.selectNextTab(nil)
        #expect(controller.currentTab === controller.tabs[2])
    }

    @Test("Split Right still shows what was showing in two panes, each with a bar")
    func splitRight() throws {
        let controller = try window()
        _ = try #require(controller.split(toward: .right))
        controller.window?.layoutIfNeeded()
        #expect(held(controller) == [["one", "two"], ["one"]])
        #expect(controller.paneBars.count == 2)
        controller.closePane(nil)
        #expect(held(controller) == [["one", "two"]])
        #expect(controller.paneBars.isEmpty)
    }

    @Test("Closing a tab two panes show closes it in that pane alone", arguments: [PaneLayout.Direction.right, .down], [0, 1])
    func closingOneOfTwoViews(direction: PaneLayout.Direction, pane index: Int) throws {
        let controller = try window()
        let first = controller.tabs[0]
        _ = try #require(controller.split(toward: direction))
        controller.window?.layoutIfNeeded()
        // With an edit: it stays in the other view, so nothing is asked.
        try controller.editorDocument.insert("typed ")
        let itsBar = try bar(controller, pane: index)
        let tab = try #require(itsBar.items.firstIndex { $0.isCurrent })
        itsBar.onClose?(tab)
        controller.window?.layoutIfNeeded()
        #expect(controller.tabs.contains { $0 === first }, "the document stays open")
        #expect(controller.editors.contains { $0.document.id == first.id }, "and is still shown")
        #expect((try? first.document.text(in: TextRange(start: 0, end: 6))) == "typed ")
        if index == 1 {
            #expect(controller.editors.count == 1, "a pane left with nothing closes")
            #expect(held(controller) == [["typed one", "two"]])
        } else {
            #expect(held(controller) == [["two"], ["typed one"]], "the other tab shows in its place")
        }
        // The last view of it closes the document, and asks.
        var asked = false
        controller.askToSave = { _ in asked = true; return .discard }
        let last = try bar(controller, pane: index == 1 ? 0 : 1)
        let shown = try #require(last.items.firstIndex { $0.isCurrent })
        last.onClose?(shown)
        #expect(asked)
        #expect(!controller.tabs.contains { $0 === first })
    }

    @Test("Close Tab in the menu of a tab two panes show closes that pane's alone")
    func closingOneOfTwoViewsByMenu() throws {
        let controller = try window()
        _ = try #require(controller.split(toward: .right))
        controller.window?.layoutIfNeeded()
        try choose("Close Tab", pane: 1, tab: 0, of: controller)
        #expect(held(controller) == [["one", "two"]])
        #expect(controller.currentTab === controller.tabs[0])
    }

    @Test("A saved session keeps which tabs each pane held")
    func session() throws {
        let controller = try window(3)
        // Only tabs with text are saved: all of these have some.
        try choose("Add to Split Screen", tab: 2, of: controller)
        let saved = try #require(controller.sessionWindow()?.split)
        #expect(saved.panes.map(\.tabs) == [[0, 1], [2]])
    }
}
