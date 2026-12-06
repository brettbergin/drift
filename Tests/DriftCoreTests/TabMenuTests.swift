import DriftCore
import Testing

@Suite("Tab menu")
struct TabMenuTests {
    private func titles(_ items: [TabMenu.Item?]) -> [String?] {
        items.map { $0?.title }
    }

    @Test("A tab in the first pane can be added to the split screen")
    func firstPane() {
        let items = TabMenu.items(inFirstPane: true, here: 2, tabs: 2)
        #expect(titles(items) == ["Add to Split Screen", nil, "Move Tab to New Window", "Close Tab"])
        #expect(items[0] == TabMenu.Item("Add to Split Screen", .addToSplitScreen))
    }

    @Test("The first pane's only tab stays: it cannot be added to the split screen")
    func onlyTab() {
        #expect(TabMenu.items(inFirstPane: true, here: 1, tabs: 3)[0]?.enabled == false)
    }

    @Test("A tab in the split screen can exit it, even its pane's only one")
    func inSplit() {
        let items = TabMenu.items(inFirstPane: false, here: 1, tabs: 2)
        #expect(items[0] == TabMenu.Item("Exit Split Screen", .exitSplitScreen))
        #expect(!titles(items).contains("Add to Split Screen"))
    }

    @Test("The only tab, or a window that keeps its tabs, cannot move a tab to a new window")
    func moving() {
        #expect(TabMenu.items(inFirstPane: true, here: 1, tabs: 1)[2]?.enabled == false)
        #expect(TabMenu.items(inFirstPane: true, here: 2, tabs: 2, canMove: false)[2]?.enabled == false)
        #expect(TabMenu.items(inFirstPane: true, here: 2, tabs: 2)[2]?.enabled == true)
    }
}
