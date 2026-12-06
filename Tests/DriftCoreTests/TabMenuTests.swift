import DriftCore
import Testing

@Suite("Tab menu")
struct TabMenuTests {
    private func titles(_ items: [TabMenu.Item?]) -> [String?] {
        items.map { $0?.title }
    }

    @Test("A tab in a window of one pane can be added to a split screen")
    func onePane() {
        let items = TabMenu.items(panes: 1, showing: 1, tabs: 2)
        #expect(titles(items) == ["Add to Split Screen", nil, "Move Tab to New Window", "Close Tab"])
        #expect(items[0]?.action == .addToSplitScreen)
        #expect(items[0]?.enabled == true)
    }

    @Test("A tab no pane shows, beside a split, can be added to it")
    func notShown() {
        let items = TabMenu.items(panes: 2, showing: 0, tabs: 3)
        #expect(items[0] == TabMenu.Item("Add to Split Screen", .addToSplitScreen))
    }

    @Test("A tab a pane shows, while there is another pane, can exit the split screen")
    func inSplit() {
        let items = TabMenu.items(panes: 2, showing: 1, tabs: 2)
        #expect(items[0] == TabMenu.Item("Exit Split Screen", .exitSplitScreen))
        #expect(!titles(items).contains("Add to Split Screen"))
    }

    @Test("A window as split as it gets offers adding, but it cannot be chosen")
    func full() {
        let items = TabMenu.items(panes: PaneLayout.maximumPanes, showing: 0, tabs: 40)
        #expect(items[0] == TabMenu.Item("Add to Split Screen", .addToSplitScreen, enabled: false))
    }

    @Test("The only tab, or a window that keeps its tabs, cannot move a tab to a new window")
    func moving() {
        #expect(TabMenu.items(panes: 1, showing: 1, tabs: 1)[2]?.enabled == false)
        #expect(TabMenu.items(panes: 1, showing: 1, tabs: 2, canMove: false)[2]?.enabled == false)
        #expect(TabMenu.items(panes: 1, showing: 1, tabs: 2)[2]?.enabled == true)
    }
}
