import Testing
@testable import DriftCore

/// What flow found, as a graph to draw: a node for each function a
/// path goes through, a line for each hop, and each node as far down
/// as it is from the nearest source.
@Suite("Flow, as a graph")
struct FlowGraphTests {
    private func place(_ line: UInt64) -> Flow.Place {
        Flow.Place(line: line, column: 4, endLine: line, endColumn: 9)
    }

    /// A function, as (file, name, the line it is on). A nil name is
    /// the top of the file.
    private typealias Function = (file: String, name: String?, line: UInt64)

    private func end(_ rule: String, in function: Function) -> Flow.End {
        Flow.End(
            rule: rule, kind: "kind", file: function.file, function: function.name,
            functionAt: function.name == nil ? nil : place(function.line), at: place(function.line + 1), text: ""
        )
    }

    /// A path from a source in the first of `functions` through each
    /// of the rest to a sink in the last.
    private func path(_ functions: [Function], _ kinds: [Flow.HopKind]? = nil) -> Flow.Path {
        let hops = functions.indices.dropFirst().map { index in
            Flow.Hop(
                kind: kinds?[index - 1] ?? .calls, file: functions[index - 1].file, at: place(50), text: "",
                from: functions[index - 1].name, to: functions[index].name, toFile: functions[index].file,
                toAt: functions[index].name == nil ? Flow.Place(line: 0, column: 0, endLine: 0, endColumn: 0) : place(functions[index].line),
                resolved: Flow.Resolved(how: "name", candidates: 1, sameFile: false), confidence: 0.6
            )
        }
        return Flow.Path(source: end("Source", in: functions[0]), hops: Array(hops), sink: end("Sink", in: functions[functions.count - 1]), confidence: 1)
    }

    private let search: Function = ("app.py", "search", 5)
    private let find: Function = ("app.py", "find", 10)
    private let run: Function = ("db.py", "run", 0)

    @Test("A path is a node for each function it goes through and a line for each hop")
    func onePath() {
        let graph = FlowGraph([path([search, find, run])])
        #expect(graph.nodes.map(\.title) == ["search", "find", "run"])
        #expect(graph.nodes.map(\.file) == ["app.py", "app.py", "db.py"])
        #expect(graph.nodes.map(\.layer) == [0, 1, 2])
        #expect(graph.nodes.map(\.hasSource) == [true, false, false])
        #expect(graph.nodes.map(\.hasSink) == [false, false, true])
        #expect(graph.nodes.map(\.at?.line) == [5, 10, 0])
        #expect(graph.edges == [
            FlowGraph.Edge(from: 0, to: 1, kind: .calls, paths: 1),
            FlowGraph.Edge(from: 1, to: 2, kind: .calls, paths: 1),
        ])
        #expect(graph.layers == [[0], [1], [2]])
    }

    @Test("A source and a sink in one function are one node and no lines")
    func oneFunction() {
        let graph = FlowGraph([path([search])])
        #expect(graph.nodes.count == 1)
        #expect(graph.nodes.first?.hasSource == true)
        #expect(graph.nodes.first?.hasSink == true)
        #expect(graph.edges.isEmpty)
        #expect(FlowGraph([]).nodes.isEmpty)
        #expect(FlowGraph([]).layers.isEmpty)
    }

    @Test("Paths that go through the same function share its node, and a hop two paths make is one line that says so")
    func shared() {
        let other: Function = ("app.py", "other", 20)
        let graph = FlowGraph([path([search, find, run]), path([other, find, run]), path([search, run])])
        #expect(graph.nodes.map(\.title) == ["search", "find", "run", "other"])
        #expect(graph.edges == [
            FlowGraph.Edge(from: 0, to: 1, kind: .calls, paths: 1),
            FlowGraph.Edge(from: 1, to: 2, kind: .calls, paths: 2),
            FlowGraph.Edge(from: 3, to: 1, kind: .calls, paths: 1),
            FlowGraph.Edge(from: 0, to: 2, kind: .calls, paths: 1),
        ])
        // A node is as far down as the shortest way to it from a source.
        #expect(graph.nodes.map(\.layer) == [0, 1, 1, 0], "run is one hop from search")
        #expect(graph.layers == [[0, 3], [2, 1]], "run is reached from the first source alone, find from both")
        #expect(graph.nodes.map(\.hasSource) == [true, false, false, true])
        #expect(graph.nodes.map(\.hasSink) == [false, false, true, false])
    }

    @Test("A layer is in the order of what reaches it from the layer above, so that lines cross as little as may be")
    func order() {
        // As a look finds them: the paths with no hops first, then the
        // longer ones, whatever function they start in.
        let notes: Function = ("app.py", "notes", 0)
        let ping: Function = ("app.py", "ping", 10)
        let list: Function = ("app.py", "list", 20)
        let export: Function = ("app.py", "export", 30)
        let forOwner: Function = ("db.py", "for_owner", 0)
        let report: Function = ("reports.py", "report", 0)
        let graph = FlowGraph([
            path([notes]), path([ping]), path([list, forOwner]), path([export, report]), path([notes, find, run]),
        ])
        #expect(graph.nodes.map(\.title) == ["notes", "ping", "list", "for_owner", "export", "report", "find", "run"])
        // `find` is under `notes`, the first source, and so comes
        // first in its layer though it was found last.
        #expect(graph.layers == [[0, 1, 2, 4], [6, 3, 5], [7]])
        // What nothing in the layer above reaches comes after what
        // something does, in the order it was found.
        let ring = FlowGraph([path([search, find, run]), path([run, find, search])])
        #expect(ring.layers == [[0, 2], [1]])
    }

    @Test("Functions are told apart by where they are, not by what they are called")
    func identity() {
        let sameName: Function = ("other.py", "run", 0)
        let nameless: Function = ("app.py", "", 30)
        let alsoNameless: Function = ("app.py", "", 40)
        let top: Function = ("app.py", nil, 0)
        let graph = FlowGraph([path([search, run]), path([search, sameName]), path([nameless, run]), path([alsoNameless, run]), path([top, run])])
        #expect(graph.nodes.map(\.title) == ["search", "run", "run", "a function with no name", "a function with no name", "the top of app.py"])
        #expect(graph.nodes.map(\.file) == ["app.py", "db.py", "other.py", "app.py", "app.py", "app.py"])
        #expect(graph.nodes.count == 6 && graph.nodes[5].at == nil, "the top of a file is nowhere in particular")
        #expect(graph.edges.map(\.to) == [1, 2, 1, 1, 1])
        // The top of a file is one place, whether a path starts there
        // or is handed back to it.
        let back = FlowGraph([path([top, run]), path([search, top], [.returns])])
        #expect(back.nodes.map(\.title) == ["the top of app.py", "run", "search"])
        #expect(back.edges.map(\.to) == [1, 0])
    }

    @Test("A line goes the way the data goes, whatever kind of hop it is")
    func kinds() {
        // `param` hands back to `search`, which encloses `later`.
        let param: Function = ("app.py", "param", 0)
        let later: Function = ("app.py", "later", 7)
        let graph = FlowGraph([path([param, search, later], [.returns, .encloses])])
        #expect(graph.edges == [
            FlowGraph.Edge(from: 0, to: 1, kind: .returns, paths: 1),
            FlowGraph.Edge(from: 1, to: 2, kind: .encloses, paths: 1),
        ])
        // The same two functions joined two ways are two lines.
        let both = FlowGraph([path([param, search], [.returns]), path([param, search], [.calls])])
        #expect(both.edges.map(\.kind) == [.returns, .calls])
    }

    @Test("Functions that reach each other in a ring are still laid out")
    func ring() {
        let graph = FlowGraph([path([search, find, run]), path([run, find, search])])
        #expect(graph.nodes.count == 3)
        #expect(graph.nodes.map(\.layer) == [0, 1, 0], "search and run each hold a source")
        #expect(graph.edges.count == 4)
    }
}
