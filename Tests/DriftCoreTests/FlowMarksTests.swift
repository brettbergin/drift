import Testing
@testable import DriftCore

/// The lines a flow path passes through, marked in each file it
/// touches: which lines in which file, what each step is, and which is
/// the step the list is on; and how the engine is asked to keep them,
/// so that they stay on their text through edits.
@Suite("Flow, marked in the files")
struct FlowMarksTests {
    private func place(_ line: UInt64) -> Flow.Place {
        Flow.Place(line: line, column: 4, endLine: line, endColumn: 7)
    }

    private func end(_ rule: String, _ file: String, _ line: UInt64) -> Flow.End {
        Flow.End(rule: rule, kind: "k", file: file, function: "f", functionAt: nil, at: place(line), text: "the line \(line)")
    }

    private func hop(_ file: String, _ line: UInt64) -> Flow.Hop {
        Flow.Hop(
            kind: .calls, file: file, at: place(line), text: "the call on \(line)", from: "from", to: "to", toFile: "to.py",
            toAt: place(0), resolved: Flow.Resolved(how: "name", candidates: 1, sameFile: false), confidence: 0.6
        )
    }

    /// From state.go, through auth.go twice, to harness.go.
    private var across: Flow.Path {
        Flow.Path(
            source: end("File contents", "state.go", 40),
            hops: [hop("auth.go", 10), hop("auth.go", 155)],
            sink: end("Outbound request", "harness.go", 161), confidence: 0.5
        )
    }

    /// A source and a sink on one line.
    private var oneLine: Flow.Path {
        Flow.Path(source: end("Typed", "run.py", 3), hops: [], sink: end("Command", "run.py", 3), confidence: 1)
    }

    private func line(_ line: UInt64, _ kind: Flow.StepKind, selected: Bool = false) -> FlowMarks.Line {
        FlowMarks.Line(line: line, kind: kind, selected: selected)
    }

    @Test("Every step of the open path is marked in its own file, and the files are those the path touches, in its order")
    func everyStep() {
        var list = FlowList(grouping: .none)
        list.update([across, oneLine])
        #expect(list.open == 0)
        #expect(FlowMarks.files(of: list) == ["state.go", "auth.go", "harness.go"])
        #expect(FlowMarks.lines(of: list, in: "state.go") == [line(40, .source)])
        #expect(FlowMarks.lines(of: list, in: "auth.go") == [line(10, .hop), line(155, .hop)])
        #expect(FlowMarks.lines(of: list, in: "harness.go") == [line(161, .sink)])
        #expect(FlowMarks.lines(of: list, in: "run.py").isEmpty, "a path that is not open marks nothing")
        #expect(FlowMarks.lines(of: list, in: "other.go").isEmpty)
    }

    @Test("The step the list is on is the one selected; on the path's own row none is; a path closed marks nothing")
    func selected() {
        var list = FlowList(grouping: .none)
        list.update([across, oneLine])
        #expect(FlowMarks.lines(of: list, in: "auth.go").allSatisfy { !$0.selected }, "the path's own row")
        list.select(path: 0, step: 2)
        #expect(FlowMarks.lines(of: list, in: "auth.go") == [line(10, .hop), line(155, .hop, selected: true)])
        #expect(FlowMarks.lines(of: list, in: "harness.go") == [line(161, .sink)])
        list.select(path: 0, step: 3)
        #expect(FlowMarks.lines(of: list, in: "auth.go") == [line(10, .hop), line(155, .hop)])
        #expect(FlowMarks.lines(of: list, in: "harness.go") == [line(161, .sink, selected: true)])
        // Closed: nothing is marked anywhere.
        list.select(0)
        list.toggle()
        #expect(list.open == nil)
        #expect(FlowMarks.files(of: list).isEmpty)
        #expect(FlowMarks.lines(of: list, in: "state.go").isEmpty)
    }

    @Test("A line two steps are on is marked once, as the first of them, and is selected if either is")
    func sharedLine() {
        var list = FlowList(grouping: .none)
        list.update([oneLine])
        #expect(FlowMarks.lines(of: list, in: "run.py") == [line(3, .source)])
        list.select(path: 0, step: 1)
        #expect(FlowMarks.lines(of: list, in: "run.py") == [line(3, .source, selected: true)])
    }

    @Test("The engine keeps each line under flow's own name with what it is and where it was found, and gives it back where it is now")
    func kept() throws {
        let lines = [line(10, .hop), line(155, .hop, selected: true), line(161, .sink)]
        let asked = FlowMarks.marks(lines)
        let marks = try #require(asked.array)
        try #require(marks.count == 3)
        #expect(marks.map { $0["line"]?.number } == [10, 155, 161])
        #expect(FlowMarks.owner.contains("."), "no feature can have a name with a dot in it")
        // The engine lists them back, moved down two lines by an edit,
        // among a feature's mark of its own.
        let listed: JSONValue = .object([
            "revision": .number(4),
            "marks": .array([
                .object(["owner": .string("lint"), "line": .number(0), "note": .string("hmm"), "color": .string("red")]),
                .object(["owner": .string(FlowMarks.owner), "line": .number(12), "note": marks[0]["note"]!, "color": .string("blue")]),
                .object(["owner": .string(FlowMarks.owner), "line": .number(157), "note": marks[1]["note"]!, "color": .string("blue")]),
                .object(["owner": .string(FlowMarks.owner), "line": .number(163), "note": marks[2]["note"]!, "color": .string("blue")]),
            ]),
        ])
        let placed = FlowMarks.placed(listed)
        #expect(placed == [
            FlowMarks.Placed(line: 12, was: 10, kind: .hop),
            FlowMarks.Placed(line: 157, was: 155, kind: .hop),
            FlowMarks.Placed(line: 163, was: 161, kind: .sink),
        ])
        // What the margin shows: by line now, and the selected step's
        // line now.
        let shown = FlowMarks.shown(placed, wanted: lines)
        #expect(shown.kinds == [12: .hop, 157: .hop, 163: .sink])
        #expect(shown.selected == 157)
        #expect(FlowMarks.shown(placed, wanted: [line(10, .hop)]).selected == nil)
    }

    @Test("Two marks an edit has put on one line show as the first")
    func merged() {
        let placed = [FlowMarks.Placed(line: 5, was: 5, kind: .source), FlowMarks.Placed(line: 5, was: 6, kind: .hop)]
        let shown = FlowMarks.shown(placed, wanted: [line(5, .source), line(6, .hop, selected: true)])
        #expect(shown.kinds == [5: .source])
        #expect(shown.selected == 5)
    }

    /// A source and a sink on one line, apart on it: `eval(` at 4 to
    /// 9, what is typed at 9 to 20, and a call between them on it.
    private var apart: Flow.Path {
        var source = end("Typed", "run.py", 3), sink = end("Command", "run.py", 3)
        source.at = Flow.Place(line: 3, column: 9, endLine: 3, endColumn: 20)
        sink.at = Flow.Place(line: 3, column: 4, endLine: 3, endColumn: 21)
        var call = hop("run.py", 3)
        call.at = Flow.Place(line: 3, column: 4, endLine: 3, endColumn: 21)
        return Flow.Path(source: source, hops: [call], sink: sink, confidence: 1)
    }

    private func span(
        _ line: UInt64, _ column: UInt64, _ end: UInt64?, _ kind: Flow.StepKind, selected: Bool = false
    ) -> FlowMarks.Span {
        FlowMarks.Span(line: line, column: column, endColumn: end, kind: kind, selected: selected)
    }

    @Test("Each step's own text is a span on its line, and the one selected moves with the list along a line it shares")
    func spans() {
        var list = FlowList()
        list.update([apart])
        // The call and the sink are on the same text: one span, the
        // call's.
        #expect(FlowMarks.spans(of: list, in: "run.py") == [span(3, 9, 20, .source), span(3, 4, 21, .hop)])
        list.select(path: 0, step: 0)
        #expect(FlowMarks.spans(of: list, in: "run.py") == [span(3, 9, 20, .source, selected: true), span(3, 4, 21, .hop)])
        list.select(path: 0, step: 2)
        #expect(FlowMarks.spans(of: list, in: "run.py") == [span(3, 9, 20, .source), span(3, 4, 21, .hop, selected: true)])
        #expect(FlowMarks.spans(of: list, in: "other.py").isEmpty)
        // A step that goes on past its line goes to the end of it.
        var long = apart
        long.source.at = Flow.Place(line: 3, column: 9, endLine: 5, endColumn: 1)
        list.update([long])
        #expect(FlowMarks.spans(of: list, in: "run.py").first == span(3, 9, nil, .source))
    }

    @Test("A span is shown on the line its line's mark is on now, with its columns, the selected one last; one with no mark is not")
    func spansShown() {
        let spans = [span(3, 9, 20, .source, selected: true), span(3, 4, 21, .hop), span(8, 0, 2, .sink)]
        let placed = [FlowMarks.Placed(line: 5, was: 3, kind: .source)]
        #expect(FlowMarks.shown(spans, placed: placed) == [span(5, 4, 21, .hop), span(5, 9, 20, .source, selected: true)])
    }

    @Test("A span is drawn only where it still fits its line")
    func spanFits() {
        #expect(span(3, 4, 9, .sink).columns(on: 30) == 4..<9)
        #expect(span(3, 4, 9, .sink).columns(on: 9) == 4..<9)
        #expect(span(3, 4, 9, .sink).columns(on: 8) == nil, "an edit has made the line shorter")
        #expect(span(3, 4, nil, .sink).columns(on: 12) == 4..<12, "to the end of the line")
        #expect(span(3, 4, nil, .sink).columns(on: 4) == nil)
        #expect(span(3, 4, 4, .sink).columns(on: 12) == nil, "nothing to box")
    }
}
