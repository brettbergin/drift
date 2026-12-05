import Testing
@testable import DriftCore

/// What has been looked for before, and stepping back through it.
@Suite("SearchHistory")
struct SearchHistoryTests {
    @Test("What was looked for is kept oldest first, each once, and nothing is not kept")
    func adding() {
        var history = SearchHistory()
        history.add("one")
        history.add("two")
        history.add("")
        history.add("one")
        #expect(history.entries == ["two", "one"])
        #expect(SearchHistory(["a", "b", "a", ""]).entries == ["b", "a"])
    }

    @Test("Past the most that are kept, the oldest go")
    func capped() {
        var history = SearchHistory()
        for number in 0..<(SearchHistory.most + 5) { history.add("\(number)") }
        #expect(history.entries.count == SearchHistory.most)
        #expect(history.entries.first == "5")
        #expect(history.entries.last == "\(SearchHistory.most + 4)")
    }

    @Test("Up steps back to the oldest and stops; down comes forward, and past the newest is what was typed")
    func stepping() {
        var history = SearchHistory(["one", "two", "three"])
        let step1 = history.older(than: "thr")
        #expect(step1 == "three")
        let step2 = history.older(than: "three")
        #expect(step2 == "two")
        let step3 = history.older(than: "two")
        #expect(step3 == "one")
        let step4 = history.older(than: "one")
        #expect(step4 == nil)
        let step5 = history.newer(than: "one")
        #expect(step5 == "two")
        let step6 = history.newer(than: "two")
        #expect(step6 == "three")
        let step7 = history.newer(than: "three")
        #expect(step7 == "thr")
        let step8 = history.newer(than: "thr")
        #expect(step8 == nil, "nobody is stepping any more")
    }

    @Test("Down with nobody stepping is not the history's")
    func downFirst() {
        var history = SearchHistory(["one"])
        let step9 = history.newer(than: "")
        #expect(step9 == nil)
        let step10 = history.newer(than: "one")
        #expect(step10 == nil)
    }

    @Test("The first step back is past what the field already holds")
    func sameAsShown() {
        var history = SearchHistory(["one", "two"])
        let step11 = history.older(than: "two")
        #expect(step11 == "one")
        let step12 = history.newer(than: "one")
        #expect(step12 == "two")
        var only = SearchHistory(["one"])
        let step13 = only.older(than: "one")
        #expect(step13 == nil)
        var none = SearchHistory()
        let step14 = none.older(than: "x")
        #expect(step14 == nil)
    }

    @Test("Typing over what a step put there starts the stepping again from the newest")
    func typedOver() {
        var history = SearchHistory(["one", "two", "three"])
        let step15 = history.older(than: "")
        #expect(step15 == "three")
        let step16 = history.older(than: "three")
        #expect(step16 == "two")
        let step17 = history.older(than: "twos")
        #expect(step17 == "three")
        let step18 = history.newer(than: "three")
        #expect(step18 == "twos")
        let step19 = history.older(than: "")
        #expect(step19 == "three")
        let step20 = history.newer(than: "typed")
        #expect(step20 == nil)
    }

    @Test("Looking for something ends the stepping, and it is the newest")
    func addedWhileStepping() {
        var history = SearchHistory(["one", "two", "three"])
        let step21 = history.older(than: "")
        #expect(step21 == "three")
        let step22 = history.older(than: "three")
        #expect(step22 == "two")
        history.add("two")
        #expect(history.entries == ["one", "three", "two"])
        let step23 = history.newer(than: "two")
        #expect(step23 == nil)
        let step24 = history.older(than: "two")
        #expect(step24 == "three")
    }
}
