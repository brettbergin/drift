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
        #expect(row.views.map(\.kind) == [.files, .search, .changes, .flows])
        #expect(row.buttons.count == 4)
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
}
