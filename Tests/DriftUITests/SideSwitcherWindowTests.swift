import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The row of symbols at the foot of the side: one for each thing that
/// can be down it, and pressing one puts that there.
@MainActor
@Suite("The row of side views in a window")
struct SideSwitcherWindowTests {
    private func window() throws -> (EditorWindowController, TestFolder) {
        _ = NSApplication.shared
        let folder = try TestFolder(["src/main.rs": "fn main() {}\n", "notes.md": "# notes\n"])
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession()), contentSize: NSSize(width: 900, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { _ in .cancel }
        controller.askForFolderToOpen = { folder.path }
        controller.windowsOfTheApp = { [weak controller] in controller.map { [$0] } ?? [] }
        controller.openFolderInWindow(nil)
        controller.window?.layoutIfNeeded()
        return (controller, folder)
    }

    private func press(_ kind: SideView.Kind, in controller: EditorWindowController) throws {
        let row = controller.sideSwitcher
        let index = try #require(row.views.firstIndex { $0.kind == kind })
        row.buttons[index].performClick(nil)
        controller.window?.layoutIfNeeded()
    }

    @Test("A window on a folder has the row under its tree, with the tree's symbol chosen")
    func shown() throws {
        let (controller, folder) = try window()
        defer { withExtendedLifetime(folder) { controller.close() } }
        let row = controller.sideSwitcher
        #expect(!row.isHidden)
        #expect(row.views.map(\.kind) == [.files, .search, .changes, .flows, .console, .problems])
        #expect(row.buttons.count == 6)
        #expect(row.buttons.allSatisfy { $0.title.isEmpty && $0.image != nil && $0.toolTip != nil })
        #expect(row.chosen == .files)
        // Under the tree, as wide as it, and above the status line.
        #expect(row.frame.width == controller.sidebar.frame.width)
        #expect(row.frame.maxY == controller.sidebar.frame.minY)
        #expect(row.frame.height > 0)
    }

    @Test("Pressing a symbol puts its view down the side, and the row says it is the one shown")
    func pressing() throws {
        let (controller, folder) = try window()
        defer { withExtendedLifetime(folder) { controller.close() } }
        try press(.search, in: controller)
        #expect(!controller.searchPanel.isHidden)
        #expect(controller.sidebar.isHidden)
        #expect(controller.sideSwitcher.chosen == .search)
        try press(.changes, in: controller)
        #expect(!controller.changesPanel.isHidden)
        #expect(controller.searchPanel.isHidden)
        #expect(controller.sideSwitcher.chosen == .changes)
        try press(.files, in: controller)
        #expect(!controller.sidebar.isHidden)
        #expect(controller.changesPanel.isHidden)
        #expect(controller.sideSwitcher.chosen == .files)
        // Under whatever is down the side, the row stays.
        #expect(!controller.sideSwitcher.isHidden)
    }

    @Test("The Flow Console's symbol opens it in a tab, and Problems' its list; what is down the side stays")
    func opening() throws {
        let (controller, folder) = try window()
        defer { withExtendedLifetime(folder) { controller.close() } }
        try press(.search, in: controller)
        try press(.console, in: controller)
        #expect(controller.focusedConsole != nil)
        #expect(controller.sideSwitcher.chosen == .search && !controller.searchPanel.isHidden)
        // Picked as its button picks it: a list opened from inside a
        // button's own click takes the keyboard while the click is still
        // being tracked, which a test's process does not survive.
        controller.sideSwitcher.onPick?(.problems)
        let list = try #require(controller.palette)
        list.close()
        #expect(controller.sideSwitcher.chosen == .search)
    }

    @Test("The row goes with the side when it is put away, and with the folder")
    func hiding() throws {
        let (controller, folder) = try window()
        defer { withExtendedLifetime(folder) { controller.close() } }
        controller.toggleSidebar(nil)
        #expect(controller.sideSwitcher.isHidden)
        controller.toggleSidebar(nil)
        #expect(!controller.sideSwitcher.isHidden)
        controller.closeFolder(nil)
        #expect(controller.sideSwitcher.isHidden)
    }

    /// Drags the side's edge `dx` to the right.
    private func drag(_ controller: EditorWindowController, by dx: CGFloat) throws {
        let handle = controller.sidebarHandle
        let window = try #require(handle.window)
        let start = handle.convert(CGPoint(x: handle.bounds.midX, y: handle.bounds.midY), to: nil)
        for (type, x) in [(NSEvent.EventType.leftMouseDown, start.x), (.leftMouseDragged, start.x + dx / 2),
                          (.leftMouseDragged, start.x + dx), (.leftMouseUp, start.x + dx)] {
            let event = try #require(NSEvent.mouseEvent(
                with: type, location: CGPoint(x: x, y: start.y), modifierFlags: [], timestamp: 0,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
            ))
            switch type {
            case .leftMouseDown: handle.mouseDown(with: event)
            case .leftMouseDragged: handle.mouseDragged(with: event)
            default: handle.mouseUp(with: event)
            }
        }
        window.layoutIfNeeded()
    }

    @Test("The symbols spread across the whole side, an equal share each, and follow its edge when it is dragged")
    func spread() throws {
        let (controller, folder) = try window()
        defer { withExtendedLifetime(folder) { controller.close() } }
        let row = controller.sideSwitcher
        func check() {
            let frames = row.buttons.map(\.frame)
            let width = row.bounds.width
            #expect(abs((frames.first?.minX ?? 0) - SideRowLayout.inset) <= 1, "from the left: \(frames)")
            #expect(abs((frames.last?.maxX ?? 0) - (width - SideRowLayout.inset)) <= 1, "to the right: \(frames)")
            #expect(frames.allSatisfy { abs($0.width - frames[0].width) <= 1 }, "as wide as each other: \(frames)")
            #expect(frames.allSatisfy { $0.height == row.bounds.height }, "as tall as the row")
            #expect(row.moreButton.isHidden)
        }
        check()
        let before = row.buttons[0].frame.width
        // Not so far that the six no longer fit: then the last go behind More.
        try drag(controller, by: -50)
        #expect(row.frame.width == controller.sidebar.frame.width)
        #expect(row.buttons[0].frame.width < before, "narrower with the side")
        check()
    }
}

/// The row on its own, with more views than it has room for.
@MainActor
@Suite("The row of side views, when they do not all fit")
struct SideSwitcherOverflowTests {
    private let many: [SideView] = SideViews.all(hasFolder: true, panels: (1...8).map { .init(id: "f\($0)", title: "Panel \($0)") })

    private func row(width: CGFloat) -> SideSwitcherView {
        _ = NSApplication.shared
        let row = SideSwitcherView(frame: NSRect(x: 0, y: 0, width: width, height: SideSwitcherView.height))
        row.show(many, chosen: .files)
        row.layoutSubtreeIfNeeded()
        return row
    }

    @Test("What does not fit is in a menu behind the last symbol, in order, and choosing from it picks that view")
    func more() throws {
        let row = row(width: 240)
        #expect(!row.moreButton.isHidden)
        let shown = row.buttons.filter { !$0.isHidden }
        #expect(shown.count == 7)
        #expect(abs(row.moreButton.frame.maxX - (240 - SideRowLayout.inset)) <= 1)
        let menu = row.moreMenu()
        // The folder's six keep their symbols, and the first panel the seventh.
        #expect(menu.items.map(\.title) == ["Panel 2", "Panel 3", "Panel 4", "Panel 5", "Panel 6", "Panel 7", "Panel 8"])
        var picked: SideView.Kind?
        row.onPick = { picked = $0 }
        let item = try #require(menu.items.last)
        _ = item.target?.perform(item.action, with: item)
        #expect(picked == .feature("f8"))
    }

    @Test("The view down the side keeps its symbol, in the accent, even when it would have been in the menu")
    func chosenShown() throws {
        let row = row(width: 240)
        row.show(many, chosen: .feature("f7"))
        row.layoutSubtreeIfNeeded()
        let index = try #require(row.views.firstIndex { $0.kind == .feature("f7") })
        #expect(!row.buttons[index].isHidden)
        #expect(row.buttons[index].contentTintColor == row.theme.caret)
        #expect(!row.moreMenu().items.map(\.title).contains("Panel 7"))
    }

    @Test("Widened, the row takes the menu's views back as symbols")
    func widened() {
        let row = row(width: 240)
        row.setFrameSize(NSSize(width: 600, height: SideSwitcherView.height))
        row.layoutSubtreeIfNeeded()
        #expect(row.moreButton.isHidden)
        #expect(row.buttons.allSatisfy { !$0.isHidden })
    }
}
