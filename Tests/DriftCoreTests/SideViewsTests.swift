import DriftCore
import Testing

@Suite("The row of side views")
struct SideViewsTests {
    @Test("A window on a folder offers its four views, in order, each with a symbol and words for the pointer")
    func folder() {
        let views = SideViews.all(hasFolder: true, panels: [])
        #expect(views.map(\.kind) == [.files, .search, .changes, .flows])
        #expect(views.map(\.help) == ["Files", "Search", "Changes", "Flows"])
        #expect(views.allSatisfy { !$0.symbol.isEmpty })
        #expect(Set(views.map(\.symbol)).count == views.count)
    }

    @Test("Each panel a feature added is one more, after the folder's, called what the panel is called")
    func features() {
        let views = SideViews.all(hasFolder: true, panels: [.init(id: "todo.list", title: "Todo"), .init(id: "z.notes", title: "Notes")])
        #expect(views.map(\.kind) == [.files, .search, .changes, .flows, .feature("todo.list"), .feature("z.notes")])
        #expect(views.suffix(2).map(\.help) == ["Todo", "Notes"])
    }

    @Test("A window on no folder has only the features' panels, and with none of those there is no row")
    func noFolder() {
        #expect(SideViews.all(hasFolder: false, panels: []).isEmpty)
        let views = SideViews.all(hasFolder: false, panels: [.init(id: "todo.list", title: "Todo")])
        #expect(views.map(\.kind) == [.feature("todo.list")])
    }
}
