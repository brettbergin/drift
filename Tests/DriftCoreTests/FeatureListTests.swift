import Foundation
import Testing
@testable import DriftCore

/// A feature's panel as a window shows it: its rows, and which is
/// selected, through the feature changing what it shows.
@Suite("A feature's panel, as a window shows it")
struct FeatureListTests {
    private func item(_ id: String, _ title: String? = nil, _ detail: String = "") -> Features.Item {
        Features.Item(id: id, title: title ?? "Item \(id)", detail: detail)
    }

    private func list(_ items: [Features.Item], id: String = "todo.list") -> Features.Panel {
        Features.Panel(id: id, title: "Todo", feature: "todo", kind: .list, items: items)
    }

    @Test("A list's rows are its items, and the first is selected")
    func rows() {
        var shown = FeatureList()
        #expect(shown.panel == nil)
        #expect(shown.items.isEmpty)
        #expect(shown.selected == nil)
        shown.show(list([item("a"), item("b"), item("c")]))
        #expect(shown.panel?.id == "todo.list")
        #expect(shown.items.map(\.id) == ["a", "b", "c"])
        #expect(shown.selection == 0)
        #expect(shown.selected?.id == "a")
        #expect(shown.text.isEmpty)
    }

    @Test("The selection moves a row at a time and stops at the ends, and a row out of the list is the nearest in it")
    func moving() {
        var shown = FeatureList()
        shown.show(list([item("a"), item("b"), item("c")]))
        shown.move(by: 1)
        #expect(shown.selected?.id == "b")
        shown.move(by: 5)
        #expect(shown.selected?.id == "c")
        shown.move(by: -1)
        #expect(shown.selected?.id == "b")
        shown.move(by: -9)
        #expect(shown.selected?.id == "a")
        shown.select(2)
        #expect(shown.selection == 2)
        shown.select(7)
        #expect(shown.selection == 2)
        shown.select(-3)
        #expect(shown.selection == 0)
    }

    @Test("When the feature changes what the panel shows, the selection stays on the item it was on")
    func keeping() {
        var shown = FeatureList()
        shown.show(list([item("a"), item("b"), item("c")]))
        shown.select(1)
        // The same items, said differently: still on b.
        shown.show(list([item("a"), item("b", "Item b", "done"), item("c")]))
        #expect(shown.selection == 1)
        #expect(shown.selected?.detail == "done")
        // One put in above it: it is a row further down, and still b.
        shown.show(list([item("z"), item("a"), item("b"), item("c")]))
        #expect(shown.selection == 2)
        #expect(shown.selected?.id == "b")
        // It goes: the row it was on is the next item's.
        shown.show(list([item("z"), item("a"), item("c")]))
        #expect(shown.selection == 2)
        #expect(shown.selected?.id == "c")
        // And when the list is shorter than that, the last.
        shown.show(list([item("z")]))
        #expect(shown.selection == 0)
        #expect(shown.selected?.id == "z")
        // And none at all.
        shown.show(list([]))
        #expect(shown.selection == 0)
        #expect(shown.selected == nil)
        shown.move(by: 1)
        #expect(shown.selection == 0)
    }

    @Test("Another panel starts at its top, even if it has an item of the same name")
    func another() {
        var shown = FeatureList()
        shown.show(list([item("a"), item("b"), item("c")]))
        shown.select(2)
        shown.show(list([item("x"), item("y"), item("c")], id: "notes.list"))
        #expect(shown.selection == 0)
        #expect(shown.selected?.id == "x")
    }

    @Test("A text has what it says and no rows; and no panel has neither")
    func text() {
        var shown = FeatureList()
        shown.show(list([item("a"), item("b")]))
        shown.select(1)
        shown.show(Features.Panel(id: "todo.help", title: "Help", feature: "todo", kind: .text, items: [item("stale")], text: "one\ntwo"))
        #expect(shown.text == "one\ntwo")
        #expect(shown.items.isEmpty, "a text's rows are not shown, whatever was left in them")
        #expect(shown.selected == nil)
        #expect(shown.selection == 0)
        shown.move(by: 1)
        #expect(shown.selection == 0)
        shown.show(nil)
        #expect(shown.panel == nil)
        #expect(shown.text.isEmpty)
        #expect(shown.items.isEmpty)
        // A list's text, likewise, is not what it says.
        var other = FeatureList()
        other.show(Features.Panel(id: "todo.list", title: "Todo", feature: "todo", kind: .list, items: [], text: "stale"))
        #expect(other.text.isEmpty)
    }
}
