import DriftCore
import Testing

@Suite("Pane tabs")
struct PaneTabsTests {
    @Test("One pane holds every tab, in the window's order")
    func onePane() {
        let tabs = PaneTabs(pane: 0, tabs: [3, 1, 2])
        #expect(tabs.tabs(in: 0, order: [1, 2, 3]) == [1, 2, 3])
        #expect(tabs.count(in: 0) == 3)
        #expect(tabs.panes == [0])
    }

    @Test("A tab moved to another pane is held there and not where it was")
    func moving() {
        var tabs = PaneTabs(pane: 0, tabs: [1, 2, 3])
        tabs.remove(2, from: 0)
        tabs.add(2, to: 1)
        #expect(tabs.tabs(in: 0, order: [1, 2, 3]) == [1, 3])
        #expect(tabs.tabs(in: 1, order: [1, 2, 3]) == [2])
        #expect(tabs.panes(holding: 2) == [1])
    }

    @Test("A pane left holding nothing is forgotten")
    func emptied() {
        var tabs = PaneTabs(pane: 0, tabs: [1, 2])
        tabs.remove(2, from: 0)
        tabs.add(2, to: 1)
        tabs.remove(2, from: 1)
        #expect(tabs.panes == [0])
    }

    @Test("The same document can be held by two panes, and closing it takes it from both")
    func twice() {
        var tabs = PaneTabs(pane: 0, tabs: [1, 2])
        tabs.add(1, to: 1)
        #expect(tabs.panes(holding: 1) == [0, 1])
        tabs.add(1, to: 1)
        #expect(tabs.count(in: 1) == 1, "held once")
        tabs.remove(1)
        #expect(tabs.panes(holding: 1).isEmpty)
        #expect(tabs.panes == [0])
    }

    @Test("A closed pane's tabs go to its heir")
    func closing() {
        var tabs = PaneTabs(pane: 0, tabs: [1, 2])
        tabs.remove(2, from: 0)
        tabs.add(2, to: 1)
        tabs.add(1, to: 1)
        tabs.close(1, into: 0)
        #expect(tabs.tabs(in: 0, order: [1, 2]) == [1, 2])
        #expect(tabs.panes == [0])
    }

    @Test("Settling gives a pane every tab no pane holds, and forgets what is gone")
    func settling() {
        var tabs = PaneTabs(pane: 0, tabs: [1, 2])
        tabs.remove(2, from: 0)
        tabs.add(2, to: 5)
        tabs.settle(order: [1, 3], panes: [0], into: 0)
        #expect(tabs.tabs(in: 0, order: [1, 2, 3]) == [1, 3])
        #expect(tabs.panes == [0])
    }

    @Test("A tab that leaves gives way to the one after it, or else the one before")
    func neighbor() {
        #expect(PaneTabs.neighbor(of: 2, in: [1, 2, 3]) == 3)
        #expect(PaneTabs.neighbor(of: 3, in: [1, 2, 3]) == 2)
        #expect(PaneTabs.neighbor(of: 1, in: [1]) == nil)
    }
}
