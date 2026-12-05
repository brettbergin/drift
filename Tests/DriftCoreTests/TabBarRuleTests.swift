import Testing
@testable import DriftCore

/// When a window shows its row of tabs: whenever there is a tab worth
/// closing.
@Suite("TabBarRule")
struct TabBarRuleTests {
    @Test("Two tabs or more always show the row")
    func several() {
        #expect(TabBarRule.shows(tabCount: 2, onlyTabHasFile: false, isTransient: false))
        #expect(TabBarRule.shows(tabCount: 5, onlyTabHasFile: false, isTransient: true))
    }

    @Test("One tab on a file shows the row, so it has a close mark")
    func oneFile() {
        #expect(TabBarRule.shows(tabCount: 1, onlyTabHasFile: true, isTransient: false))
    }

    @Test("One untitled document, or a window that closes with its one file, has no row")
    func noRow() {
        #expect(!TabBarRule.shows(tabCount: 1, onlyTabHasFile: false, isTransient: false))
        #expect(!TabBarRule.shows(tabCount: 1, onlyTabHasFile: true, isTransient: true))
        #expect(!TabBarRule.shows(tabCount: 0, onlyTabHasFile: false, isTransient: false))
    }
}
