import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A right click on a tab: Add to Split Screen puts the tab in a pane of
/// its own beside the others, and Exit Split Screen takes it out again.
@MainActor
@Suite("Split screen")
struct SplitScreenTests {
    /// A window with two tabs, "one" then "two", showing the first.
    private func window() throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: "one\n"), contentSize: NSSize(width: 800, height: 400)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.open(try EditorDocument.untitled(in: session, text: "two\n"))
        controller.select(controller.tabs[0])
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// The menu a right click on tab number `index` shows.
    private func menu(_ controller: EditorWindowController, tab index: Int) throws -> NSMenu {
        let frame = controller.tabBar.tabFrames()[index]
        return try #require(controller.tabBar.menu(at: CGPoint(x: frame.midX, y: frame.midY)))
    }

    private func choose(_ title: String, on index: Int, of controller: EditorWindowController) throws {
        let menu = try menu(controller, tab: index)
        let item = try #require(menu.item(withTitle: title), "no \(title)")
        #expect(item.isEnabled, "\(title) can be chosen")
        menu.performActionForItem(at: menu.index(of: item))
    }

    @Test("A right click on a tab offers Add to Split Screen while it is in none")
    func offersAdd() throws {
        let controller = try window()
        let menu = try menu(controller, tab: 1)
        #expect(menu.item(withTitle: "Add to Split Screen")?.isEnabled == true)
        #expect(menu.item(withTitle: "Exit Split Screen") == nil)
        #expect(menu.item(withTitle: "Close Tab") != nil)
        #expect(controller.currentTab === controller.tabs[0], "a right click does not show the tab")
    }

    @Test("Add to Split Screen shows the tab side by side with what was showing, with the keyboard")
    func adding() throws {
        let controller = try window()
        let first = controller.tabs[0].id
        let second = controller.tabs[1].id
        try choose("Add to Split Screen", on: 1, of: controller)
        controller.window?.layoutIfNeeded()
        let panes = controller.editors
        #expect(panes.map(\.document.id) == [first, second], "the tab on the right")
        #expect(panes[0].frame.minX < panes[1].frame.minX)
        #expect(panes[0].frame.minY == panes[1].frame.minY, "side by side, not one above the other")
        #expect(controller.editor === panes[1])
        #expect(controller.window?.firstResponder === panes[1])
        #expect(controller.tabs.count == 2, "a split adds no tab")
    }

    @Test("A tab in a split screen offers Exit Split Screen, which closes its pane and keeps the tab")
    func exiting() throws {
        let controller = try window()
        let first = controller.tabs[0].id
        try choose("Add to Split Screen", on: 1, of: controller)
        let left = try menu(controller, tab: 0)
        #expect(left.item(withTitle: "Exit Split Screen") != nil, "the tab on the left is in it too")
        #expect(left.item(withTitle: "Add to Split Screen") == nil)

        try choose("Exit Split Screen", on: 1, of: controller)
        #expect(controller.editors.map(\.document.id) == [first])
        #expect(controller.editor === controller.editors[0], "the keyboard goes to the pane that is left")
        #expect(controller.tabs.count == 2, "the tab is still open")
        #expect(try menu(controller, tab: 1).item(withTitle: "Add to Split Screen") != nil)
    }

    @Test("Exiting a tab that is not where the keyboard is leaves the keyboard where it was")
    func exitingTheOther() throws {
        let controller = try window()
        let second = controller.tabs[1].id
        try choose("Add to Split Screen", on: 1, of: controller)
        let right = controller.editor
        try choose("Exit Split Screen", on: 0, of: controller)
        #expect(controller.editors.map(\.document.id) == [second])
        #expect(controller.editor === right)
    }

    @Test("Exiting a tab every pane shows leaves one pane on it")
    func exitingEverywhere() throws {
        let controller = try window()
        let first = controller.tabs[0].id
        _ = try #require(controller.split(toward: .right))
        try choose("Exit Split Screen", on: 0, of: controller)
        #expect(controller.editors.map(\.document.id) == [first])
    }

    @Test("Add to Split Screen keeps a file only being looked at")
    func keepsPreview() throws {
        let controller = try window()
        controller.tabs[1].isPreview = true
        try choose("Add to Split Screen", on: 1, of: controller)
        #expect(!controller.tabs[1].isPreview)
    }

    @Test("Close Tab and Move Tab to New Window in the menu are for the tab clicked")
    func otherItems() throws {
        let controller = try window()
        let first = controller.tabs[0].id
        // The second has text never saved: it is asked about.
        var asked: [String] = []
        controller.askToSave = { info in
            asked.append(info.name)
            return .discard
        }
        try choose("Close Tab", on: 1, of: controller)
        #expect(asked.count == 1)
        #expect(controller.tabs.map(\.id) == [first])
        #expect(try menu(controller, tab: 0).item(withTitle: "Move Tab to New Window")?.isEnabled == false)
    }
}
