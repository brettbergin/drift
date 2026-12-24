import Foundation
import Testing
@testable import DriftCore

/// The breadcrumbs: where the caret is, as the folders down to its
/// file and then the things the caret is inside.
@Suite("Breadcrumbs")
struct BreadcrumbsTests {
    /// A thing at `depth` whose name is at `line`, `column` and which
    /// spans `from` to `to`, each a line and a column.
    private func symbol(
        _ name: String, _ kind: String = "function", depth: Int, name line: UInt64, _ column: UInt64,
        from: (UInt64, UInt64), to: (UInt64, UInt64)
    ) -> OutlineSymbol {
        OutlineSymbol(
            name: name, kind: kind, depth: depth, line: line, column: column,
            start: TextPosition(line: from.0, column: from.1), end: TextPosition(line: to.0, column: to.1)
        )
    }

    private func at(_ line: UInt64, _ column: UInt64) -> TextPosition {
        TextPosition(line: line, column: column)
    }

    /// 0 `class Greeter:`
    /// 1 `    def greet(self):`
    /// 2 `        def inner():`
    /// 3 `            pass`
    /// 4 `        return inner`
    /// 5 ``
    /// 6 `    def farewell(self):`
    /// 7 `        pass`
    /// 8 ``
    /// 9 `def main():`
    /// 10 `    pass`
    private var python: [OutlineSymbol] {
        [
            symbol("Greeter", "class", depth: 0, name: 0, 6, from: (0, 0), to: (7, 12)),
            symbol("greet", depth: 1, name: 1, 8, from: (1, 4), to: (4, 20)),
            symbol("inner", depth: 2, name: 2, 12, from: (2, 8), to: (3, 16)),
            symbol("farewell", depth: 1, name: 6, 8, from: (6, 4), to: (7, 12)),
            symbol("main", depth: 0, name: 9, 4, from: (9, 0), to: (10, 8)),
        ]
    }

    private func names(_ caret: TextPosition, _ symbols: [OutlineSymbol]) -> [String] {
        Breadcrumbs.around(caret, in: symbols).map(\.name)
    }

    @Test("The caret is inside each thing whose span holds it, outermost first")
    func inside() {
        #expect(names(at(3, 14), python) == ["Greeter", "greet", "inner"])
        #expect(names(at(4, 10), python) == ["Greeter", "greet"], "after what is inside it ends")
        #expect(names(at(7, 9), python) == ["Greeter", "farewell"])
        #expect(names(at(10, 6), python) == ["main"])
    }

    @Test("Between the things inside it, the caret is only in what holds them")
    func between() {
        #expect(names(at(5, 0), python) == ["Greeter"])
    }

    @Test("Outside everything, the caret is inside nothing")
    func outside() {
        #expect(names(at(8, 0), python) == [])
        #expect(names(at(12, 0), python) == [], "after the last thing")
        #expect(names(at(0, 0), []) == [], "in a file that defines nothing")
    }

    @Test("A thing's first word and the end of its last line are inside it")
    func edges() {
        #expect(names(at(0, 0), python) == ["Greeter"], "on `class`")
        #expect(names(at(9, 0), python) == ["main"], "on `def`")
        #expect(names(at(10, 8), python) == ["main"], "just after its last word")
        #expect(names(at(3, 16), python) == ["Greeter", "greet", "inner"])
    }

    @Test("Where one thing ends and the next begins, the caret is in the next")
    func adjoining() {
        // Markdown: a heading's section ends where the next as high
        // begins. 0 `# One`, 2 `## Two`, 4 `## Three`, 6 `# Four`.
        let headings = [
            symbol("One", "heading", depth: 0, name: 0, 2, from: (0, 0), to: (6, 0)),
            symbol("Two", "heading", depth: 1, name: 2, 3, from: (2, 0), to: (4, 0)),
            symbol("Three", "heading", depth: 1, name: 4, 3, from: (4, 0), to: (6, 0)),
            symbol("Four", "heading", depth: 0, name: 6, 2, from: (6, 0), to: (8, 0)),
        ]
        #expect(names(at(3, 0), headings) == ["One", "Two"])
        #expect(names(at(4, 0), headings) == ["One", "Three"])
        #expect(names(at(6, 0), headings) == ["Four"])
        #expect(names(at(1, 0), headings) == ["One"])
    }

    @Test("Crumbs are the folders from the root, the file, and the things the caret is in")
    func crumbs() {
        let crumbs = Breadcrumbs.crumbs(
            file: "/work/drift/src/hello/greeter.py", relative: "src/hello/greeter.py", symbols: python, caret: at(3, 14)
        )
        #expect(crumbs.map(\.title) == ["src", "hello", "greeter.py", "Greeter", "greet", "inner"])
        #expect(crumbs.map(\.kind) == [.folder, .folder, .file, .symbol, .symbol, .symbol])
        #expect(crumbs.map(\.path) == ["src", "src/hello", "src/hello/greeter.py", nil, nil, nil])
        #expect(crumbs.map(\.position) == [nil, nil, nil, at(0, 6), at(1, 8), at(2, 12)], "a thing's crumb goes to its name")
    }

    @Test("A file at the root is its own first crumb")
    func atTheRoot() {
        let crumbs = Breadcrumbs.crumbs(file: "/work/drift/main.py", relative: "main.py", symbols: python, caret: at(10, 0))
        #expect(crumbs.map(\.title) == ["main.py", "main"])
        #expect(crumbs.map(\.path) == ["main.py", nil])
    }

    @Test("A file not under the window's folder is its name alone, with nothing beside it to list")
    func noFolder() {
        let crumbs = Breadcrumbs.crumbs(file: "/elsewhere/notes/todo.py", relative: nil, symbols: python, caret: at(8, 0))
        #expect(crumbs.map(\.title) == ["todo.py"])
        #expect(crumbs.map(\.kind) == [.file])
        #expect(crumbs.map(\.path) == [nil])
    }

    @Test("A file outside the folder the window is on says so, and where it is")
    func outsideTheFolder() {
        #expect(Breadcrumbs.outside(file: "/Users/ada/code/a/README.md", of: "b", home: "/Users/ada") == "Outside b, in ~/code/a")
        #expect(Breadcrumbs.outside(file: "/Users/ada/x.md", of: "b", home: "/Users/ada") == "Outside b, in ~")
        #expect(Breadcrumbs.outside(file: "/Users/adam/x.md", of: "b", home: "/Users/ada") == "Outside b, in /Users/adam")
    }

    @Test("The folder of a crumb on a path is where what is beside it is listed from")
    func beside() {
        #expect(Breadcrumbs.Crumb.folder(of: "src/hello/greeter.py") == "src/hello")
        #expect(Breadcrumbs.Crumb.folder(of: "src") == "")
        #expect(Breadcrumbs.Crumb.folder(of: "main.py") == "")
    }
}
