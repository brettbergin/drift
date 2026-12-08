import Foundation
import Testing
@testable import DriftCore

/// What a right click on a row of the flow list offers: everything that
/// can be done to that path, or that step, and what each does.
@Suite("Flow, a row's menu")
struct FlowMenuTests {
    private func place(_ line: UInt64, _ column: UInt64 = 4) -> Flow.Place {
        Flow.Place(line: line, column: column, endLine: line, endColumn: column + 3)
    }

    private func end(_ rule: String, _ file: String, _ function: String?, _ line: UInt64, functionAt: UInt64? = nil) -> Flow.End {
        Flow.End(
            rule: rule, kind: "kind", file: file, function: function, functionAt: functionAt.map { place($0, 0) },
            at: place(line), text: "the line \(line)"
        )
    }

    /// Request data in `search`, by one call, to SQL in `run`.
    private var through: Flow.Path {
        Flow.Path(
            source: end("Flask request data", "app.py", "search", 6, functionAt: 5),
            hops: [Flow.Hop(
                kind: .calls, file: "app.py", at: place(7), text: "run(q)", from: "search", to: "run", toFile: "db.py",
                toAt: place(0), resolved: Flow.Resolved(how: "name", candidates: 1, sameFile: false), confidence: 0.6
            )],
            sink: end("SQL execution", "db.py", "run", 1, functionAt: 0), confidence: 0.6
        )
    }

    /// A source and a sink at the top of a file, in no function.
    private var topLevel: Flow.Path {
        Flow.Path(source: end("Typed", "run.py", nil, 3), hops: [], sink: end("Command", "run.py", nil, 3), confidence: 1)
    }

    private func titles(_ items: [FlowMenu.Item?]) -> [String] {
        items.map { $0?.title ?? "-" }
    }

    private func item(_ title: String, in items: [FlowMenu.Item?]) -> FlowMenu.Item? {
        items.compactMap(\.self).first { $0.title == title }
    }

    @Test("A path's row offers every way of acting on that path")
    func pathRow() {
        var list = FlowList(grouping: .none)
        list.update([through, topLevel])
        let items = FlowMenu.items(for: list, row: 0)
        #expect(titles(items) == [
            "Collapse", "Expand All", "Collapse All",
            "-", "Go to Source", "Go to Sink", "Show Flow Graph",
            "-", "Mark Reviewed, Fine...", "Mark Needs Fixing...", "Clear Review",
            "-", "What Reaches run", "Where search Goes",
            "-", "Copy Path",
            "-", "Write Out All as a Report", "Write Out All as SARIF",
        ])
        #expect(item("Collapse", in: items)?.action == .toggle(path: 0))
        #expect(item("Go to Source", in: items)?.action == .goTo(path: 0, step: 0))
        #expect(item("Go to Sink", in: items)?.action == .goTo(path: 0, step: 2))
        #expect(item("Mark Reviewed, Fine...", in: items)?.action == .review(path: 0, .fine))
        #expect(item("Mark Needs Fixing...", in: items)?.action == .review(path: 0, .fix))
        #expect(item("Clear Review", in: items)?.enabled == false, "nothing has been said of it")
        #expect(item("Expand All", in: items)?.enabled == true, "the second is closed")
        #expect(item("Collapse All", in: items)?.enabled == true)
        // Asked about the function each end is in, by its name.
        #expect(item("What Reaches run", in: items)?.action == .ask(Flow.Ask(what: .reaches, file: "db.py", line: 0, column: 0, name: "run")))
        #expect(item("Where search Goes", in: items)?.action == .ask(Flow.Ask(what: .goes, file: "app.py", line: 5, column: 0, name: "search")))
        guard case let .copy(text)? = item("Copy Path", in: items)?.action else {
            Issue.record("Copy Path copies nothing")
            return
        }
        #expect(text.hasPrefix("Flask request data to SQL execution\n1 hop, trust 0.60\n"))
        #expect(text.contains("1. Source: Flask request data, in search, app.py:7\n   the line 6\n"))
        #expect(text.contains("3. Sink: SQL execution, in run, db.py:2\n   the line 1\n"))
        #expect(text.contains("reachability by calls, not proof"), "it says what a path is not")

        // A closed path's row opens it.
        let second = FlowMenu.items(for: list, row: 4)
        #expect(item("Expand", in: second)?.action == .toggle(path: 1))
        // Ends in no function have no function to ask about.
        #expect(item("What Reaches the top of the file", in: second)?.enabled == false)
        #expect(item("Where the top of the file Goes", in: second)?.enabled == false)
    }

    @Test("A step's row offers what can be done at that step, as well as to its path")
    func stepRow() {
        var list = FlowList(grouping: .none)
        list.update([through, topLevel])
        let items = FlowMenu.items(for: list, row: 2)
        #expect(titles(items) == [
            "Go to Step", "Collapse Path", "Expand All", "Collapse All",
            "-", "Go to Source", "Go to Sink", "Show Flow Graph",
            "-", "Mark Reviewed, Fine...", "Mark Needs Fixing...", "Clear Review",
            "-", "What Reaches Here", "Where Does This Go", "Mark the Name Here as a Source", "Mark the Name Here as a Sink",
            "-", "Copy Path", "Copy Location",
            "-", "Write Out All as a Report", "Write Out All as SARIF",
        ])
        #expect(item("Go to Step", in: items)?.action == .goTo(path: 0, step: 1))
        #expect(item("Collapse Path", in: items)?.action == .toggle(path: 0))
        #expect(item("What Reaches Here", in: items)?.action == .ask(Flow.Ask(what: .reaches, file: "app.py", line: 7, column: 4)))
        #expect(item("Where Does This Go", in: items)?.action == .ask(Flow.Ask(what: .goes, file: "app.py", line: 7, column: 4)))
        #expect(item("Mark the Name Here as a Source", in: items)?.action == .mark(path: 0, step: 1, .source))
        #expect(item("Mark the Name Here as a Sink", in: items)?.action == .mark(path: 0, step: 1, .sink))
        #expect(item("Copy Location", in: items)?.action == .copy("app.py:8"))
    }

    @Test("What can be done depends on how things stand: what was said, and what is open")
    func standing() {
        var list = FlowList(grouping: .none)
        var fine = through
        fine.review = Flow.Review(verdict: .fine, note: "checked")
        list.update([fine])
        // A heading, then the path.
        #expect(FlowMenu.items(for: list, row: 0).isEmpty, "a heading offers nothing")
        let items = FlowMenu.items(for: list, row: 1)
        #expect(item("Clear Review", in: items)?.enabled == true)
        #expect(item("Clear Review", in: items)?.action == .review(path: 0, nil))
        #expect(item("Expand All", in: items)?.enabled == false, "every path is open")
        guard case let .copy(text)? = item("Copy Path", in: items)?.action else {
            Issue.record("Copy Path copies nothing")
            return
        }
        #expect(text.contains("1 hop, trust 0.60, fine: checked\n"))
        list.closeAll()
        #expect(item("Collapse All", in: FlowMenu.items(for: list, row: 1))?.enabled == false, "no path is open")
        #expect(FlowMenu.items(for: list, row: 9).isEmpty, "a row that is not there offers nothing")
    }
}
