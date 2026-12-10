import DriftCore
import Testing

@Suite("Editor menu")
struct EditorMenuTests {
    /// Everything there is to act on: a name, a selection, a changed
    /// line, and a tab that can go to the split screen.
    private let everything = EditorMenu.Here(name: true, selection: true, changed: true, inFirstPane: true, tabsInPane: 2)

    private func ids(_ entries: [EditorMenu.Entry?]) -> [String?] {
        entries.map { entry in
            switch entry {
            case let .command(id)?: id
            case .addToSplitScreen?: "+split"
            case .exitSplitScreen?: "-split"
            case nil: nil
            }
        }
    }

    @Test("With everything to act on, every group is there, each once, between separators")
    func everythingShown() {
        #expect(ids(EditorMenu.entries(everything) { _ in true }) == [
            "go.definition", "go.peek_definition", "go.references", "go.implementation", "go.callers", nil,
            "code.rename", "code.quick_fix", "code.format", nil,
            "edit.cut", "edit.copy", "edit.paste", nil,
            "flow.goes_from_here", "flow.reaches_here", "flow.origin",
            "flow.mark_source", "flow.mark_sink", "flow.mark_check", "flow.sanction",
            "flow.point_capability", "flow.why_capability", nil,
            "git.blame_line", "git.function_history", "git.stage_change", "git.discard_change", nil,
            "+split",
        ])
    }

    @Test("What does not apply now is left out, not shown off")
    func leftOut() {
        let server: Set = ["go.implementation", "go.callers", "code.rename", "code.quick_fix", "code.format"]
        let shown = ids(EditorMenu.entries(everything) { !server.contains($0) })
        for id in server { #expect(!shown.contains(id), "\(id) is shown") }
        #expect(shown.contains("go.definition"))
    }

    @Test("A group with nothing left goes, and so does its separator: none leads, trails, or doubles")
    func noEmptyGroups() {
        let entries = EditorMenu.entries(everything) { !$0.hasPrefix("code.") && !$0.hasPrefix("git.") }
        let shown = ids(entries)
        #expect(shown.first != nil)
        #expect(shown.last != nil)
        for (one, next) in zip(shown, shown.dropFirst()) { #expect(one != nil || next != nil) }
        #expect(!shown.contains { $0?.hasPrefix("code.") == true })
    }

    @Test("Nothing applies: nothing is shown")
    func nothing() {
        let here = EditorMenu.Here(name: false, selection: false, changed: false, inFirstPane: true, tabsInPane: 1)
        #expect(EditorMenu.entries(here) { _ in false }.isEmpty)
    }

    @Test("With no name at the click, what is asked of a name is left out")
    func noName() {
        var here = everything
        here.name = false
        let shown = ids(EditorMenu.entries(here) { _ in true })
        for id in ["go.definition", "go.peek_definition", "go.references", "go.implementation", "go.callers",
                   "code.rename", "flow.mark_source", "flow.mark_sink", "flow.mark_check"] {
            #expect(!shown.contains(id), "\(id) is shown")
        }
        #expect(shown.contains("code.format"))
        #expect(shown.contains("flow.goes_from_here"))
    }

    @Test("Cut and Copy only with something selected; Paste either way")
    func selection() {
        var here = everything
        here.selection = false
        let shown = ids(EditorMenu.entries(here) { _ in true })
        #expect(!shown.contains("edit.cut"))
        #expect(!shown.contains("edit.copy"))
        #expect(shown.contains("edit.paste"))
    }

    @Test("A change is staged or discarded from its own line only")
    func change() {
        var here = everything
        here.changed = false
        let shown = ids(EditorMenu.entries(here) { _ in true })
        #expect(!shown.contains("git.stage_change"))
        #expect(!shown.contains("git.discard_change"))
        #expect(shown.contains("git.blame_line"))
    }

    @Test("The split screen: added to from a first pane with another tab, left from any other pane")
    func split() {
        var here = everything
        here.tabsInPane = 1
        #expect(!ids(EditorMenu.entries(here) { _ in true }).contains { $0?.hasSuffix("split") == true })
        here.inFirstPane = false
        #expect(ids(EditorMenu.entries(here) { _ in true }).last == "-split")
    }

    @Test("Whether a line is in a change: added and modified lines are; a removal is at the line it was above")
    func changedLines() {
        let changes = [
            Git.LineChange(kind: .added, line: 2, count: 2, oldLine: 2, oldCount: 0),
            Git.LineChange(kind: .removed, line: 7, count: 0, oldLine: 6, oldCount: 3),
            Git.LineChange(kind: .modified, line: 10, count: 1, oldLine: 9, oldCount: 1),
        ]
        #expect(!EditorMenu.changed(line: 1, in: changes))
        #expect(EditorMenu.changed(line: 2, in: changes))
        #expect(EditorMenu.changed(line: 3, in: changes))
        #expect(!EditorMenu.changed(line: 4, in: changes))
        #expect(EditorMenu.changed(line: 7, in: changes))
        #expect(!EditorMenu.changed(line: 8, in: changes))
        #expect(EditorMenu.changed(line: 10, in: changes))
        #expect(!EditorMenu.changed(line: 11, in: changes))
    }
}
