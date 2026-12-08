import Foundation
import Testing
@testable import DriftCore

/// What flow found, as a person reads and walks it: how a path and each
/// of its steps is said, and the list a panel shows, in which any of the
/// paths may be open with its steps under it.
@Suite("Flow, as a list")
struct FlowListTests {
    private func place(_ line: UInt64, _ column: UInt64 = 4) -> Flow.Place {
        Flow.Place(line: line, column: column, endLine: line, endColumn: column + 3)
    }

    private func end(_ rule: String, _ kind: String, _ file: String, _ function: String?, _ line: UInt64) -> Flow.End {
        Flow.End(rule: rule, kind: kind, file: file, function: function, functionAt: nil, at: place(line), text: "the line \(line)")
    }

    private func hop(
        _ kind: Flow.HopKind, to: String?, _ file: String, _ line: UInt64, candidates: Int? = 1, sameFile: Bool? = false
    ) -> Flow.Hop {
        Flow.Hop(
            kind: kind, file: file, at: place(line), text: "the call on \(line)", from: "from", to: to, toFile: "to.py",
            toAt: place(0), resolved: Flow.Resolved(how: candidates == nil ? "written" : "name", candidates: candidates, sameFile: sameFile),
            confidence: 0.6
        )
    }

    /// Request data in `search`, by two calls, to SQL in `run`.
    private var through: Flow.Path {
        Flow.Path(
            source: end("Flask request data", "request", "app.py", "search", 6),
            hops: [hop(.calls, to: "find", "app.py", 7, sameFile: true), hop(.calls, to: "run", "app.py", 11)],
            sink: end("SQL execution", "sql", "db.py", "run", 1), confidence: 0.48
        )
    }

    /// A source and a sink in one function with no name.
    private var direct: Flow.Path {
        Flow.Path(
            source: end("Express request data", "request", "server.js", "", 30),
            hops: [], sink: end("Command execution", "command", "server.js", "", 30), confidence: 1
        )
    }

    // MARK: How a path is said

    @Test("A path whose steps are all on one line says so; one that leaves the line, or the file, does not")
    func oneLine() {
        #expect(direct.isOnOneLine)
        #expect(!through.isOnOneLine)
        var apart = direct
        apart.sink.at = place(31)
        #expect(!apart.isOnOneLine)
        #expect(apart.summary == "in one function, trust 1.00")
        apart = direct
        apart.sink.file = "other.js"
        #expect(!apart.isOnOneLine)
        apart = direct
        apart.sink.at.endLine = 31
        #expect(!apart.isOnOneLine, "a step that goes on to the next line")
        var hopped = direct
        hopped.hops = [hop(.calls, to: "run", "server.js", 30)]
        #expect(hopped.summary == "1 hop, on one line, trust 1.00")
    }

    @Test("A step knows which part of its line, as shown, it is")
    func shownSpan() {
        // `    q = request.args.get('q')`: shown without its four spaces.
        var step = Flow.Step(
            kind: .source, title: "", detail: "", file: "app.py",
            at: Flow.Place(line: 6, column: 8, endLine: 6, endColumn: 20), text: "q = request.args.get('q')", indent: 4
        )
        #expect(step.shownSpan == 4..<16)
        #expect((step.text as NSString).substring(with: NSRange(step.shownSpan!)) == "request.args")
        step.indent = nil
        #expect(step.shownSpan == nil, "an engine that does not say")
        step.indent = 4
        step.at.endLine = 8
        #expect(step.shownSpan == 4..<25, "on past its line: to the end of what is shown")
        step.at = Flow.Place(line: 6, column: 2, endLine: 6, endColumn: 6)
        #expect(step.shownSpan == nil, "in the space that is not shown")
        step.at = Flow.Place(line: 6, column: 26, endLine: 6, endColumn: 40)
        step.text = "q = request\u{2026}"
        #expect(step.shownSpan == nil, "past where a long line is cut")
        step.at = Flow.Place(line: 6, column: 8, endLine: 6, endColumn: 40)
        #expect(step.shownSpan == 4..<12, "as much as is shown")
    }

    @Test("A path is called by where it starts and where it ends, and says how long it is and how far to trust it")
    func title() {
        #expect(through.title == "Flask request data to SQL execution")
        #expect(through.summary == "2 hops, trust 0.48")
        #expect(direct.summary == "in one function, on one line, trust 1.00")
        var one = through
        one.hops.removeLast()
        one.confidence = 0.8
        #expect(one.summary == "1 hop, trust 0.80")
        // A path that is listed is trusted some: not rounded to none.
        one.confidence = 0.004
        #expect(one.summary == "1 hop, trust under 0.01")
    }

    @Test("A path's steps are its source, each hop, and its sink, each with where it is and its line")
    func steps() {
        let steps = through.steps
        #expect(steps.map(\.title) == ["Source: Flask request data", "Calls find", "Calls run", "Sink: SQL execution"])
        #expect(steps.map(\.detail) == [
            "in search", "by name: the function of that name in this file", "by name: the only function of that name", "in run",
        ])
        #expect(steps.map(\.file) == ["app.py", "app.py", "app.py", "db.py"])
        #expect(steps.map(\.at.line) == [6, 7, 11, 1])
        #expect(steps.map(\.text) == ["the line 6", "the call on 7", "the call on 11", "the line 1"])
        #expect(steps.map(\.kind) == [.source, .hop, .hop, .sink])
        #expect(steps.first?.place == "app.py:7", "as a person counts lines")
        #expect(direct.steps.map(\.detail) == ["in a function with no name", "in a function with no name"])
    }

    @Test("Each kind of hop, and each way of working one out, has its own words")
    func hops() {
        func said(_ hop: Flow.Hop) -> String {
            let path = Flow.Path(source: through.source, hops: [hop], sink: through.sink, confidence: 1)
            guard let step = path.steps.dropFirst().first else { return "no such step" }
            return "\(step.title) (\(step.detail))"
        }
        #expect(said(hop(.returns, to: "search", "app.py", 4, sameFile: true)) == "Hands back to search (by name: the function of that name in this file)")
        #expect(said(hop(.returns, to: nil, "app.py", 4, candidates: 3)) == "Hands back to the top of the file (by name: one of 3 functions of that name)")
        #expect(said(hop(.calls, to: "run", "app.py", 4, candidates: 2, sameFile: true)) == "Calls run (by name: one of 2 functions of that name in this file)")
        #expect(said(hop(.encloses, to: "later", "app.py", 4, candidates: nil, sameFile: nil)) == "Encloses later (written inside it)")
        #expect(said(hop(.encloses, to: "", "app.py", 4, candidates: nil, sameFile: nil)) == "Encloses a function with no name (written inside it)")
        let top = Flow.Path(source: end("Typed", "input", "run.py", nil, 0), hops: [], sink: through.sink, confidence: 1)
        #expect(top.steps.first?.detail == "at the top of the file")
    }

    // MARK: The list

    @Test("A list of what was found has the first path open: its row, then its steps, then the other paths")
    func rows() {
        var list = FlowList()
        #expect(list.rows.isEmpty)
        #expect(list.selected == nil)
        list.update([through, direct])
        #expect(list.open == 0)
        #expect(list.rows == [.path(0), .step(path: 0, step: 0), .step(path: 0, step: 1), .step(path: 0, step: 2), .step(path: 0, step: 3), .path(1)])
        #expect(list.selected == .path(0))
        #expect(list.selectedStep == nil, "a path's own row is no step")
    }

    @Test("Moving goes row by row and stops at the ends")
    func moving() {
        var list = FlowList()
        list.update([through, direct])
        list.move(by: 1)
        #expect(list.selected == .step(path: 0, step: 0))
        #expect(list.selectedStep?.title == "Source: Flask request data")
        list.move(by: 3)
        #expect(list.selected == .step(path: 0, step: 3))
        list.move(by: 1)
        #expect(list.selected == .path(1))
        list.move(by: 5)
        #expect(list.selected == .path(1), "there is nothing under the last row")
        list.move(by: -100)
        #expect(list.selected == .path(0))
        list.select(3)
        #expect(list.selected == .step(path: 0, step: 2))
        list.select(99)
        #expect(list.selected == .step(path: 0, step: 2), "a row that is not there selects nothing")
    }

    @Test("Opening a path leaves the others as they were, and the selection stays on the path")
    func toggling() {
        var list = FlowList()
        list.update([through, direct])
        list.select(5)
        #expect(list.selected == .path(1))
        list.toggle()
        #expect(list.opened == [0, 1], "the first is still open")
        #expect(list.open == 1, "the open path the selection is in")
        #expect(list.rows == [
            .path(0), .step(path: 0, step: 0), .step(path: 0, step: 1), .step(path: 0, step: 2), .step(path: 0, step: 3),
            .path(1), .step(path: 1, step: 0), .step(path: 1, step: 1),
        ])
        #expect(list.selected == .path(1), "it is still the path that was chosen")
        list.toggle()
        #expect(list.opened == [0])
        #expect(list.open == nil, "the path the selection is in is closed")
        #expect(list.rows == [.path(0), .step(path: 0, step: 0), .step(path: 0, step: 1), .step(path: 0, step: 2), .step(path: 0, step: 3), .path(1)])
        #expect(list.selected == .path(1))
        // A step's row has nothing to open.
        list.select(0)
        list.move(by: 1)
        let before = list
        list.toggle()
        #expect(list == before)
    }

    @Test("A path can be opened or closed from any of its rows, and every path at once")
    func openingEvery() {
        var list = FlowList()
        list.update([through, direct])
        list.move(by: 2)
        #expect(list.selected == .step(path: 0, step: 1))
        // Closing the path a step is of puts the selection on its row.
        list.toggle(path: 0)
        #expect(list.opened.isEmpty)
        #expect(list.selected == .path(0))
        list.toggle(path: 1)
        #expect(list.opened == [1])
        #expect(list.selected == .path(1))
        list.toggle(path: 7)
        #expect(list.opened == [1], "there is no such path")
        list.openAll()
        #expect(list.opened == [0, 1])
        #expect(list.rows.count == 2 + 4 + 2)
        list.select(path: 1, step: 1)
        list.closeAll()
        #expect(list.opened.isEmpty)
        #expect(list.rows == [.path(0), .path(1)])
        #expect(list.selected == .path(1), "on the row of the path its step was of")
    }

    @Test("Walking a path goes step by step from its source to its sink, and no further")
    func walking() {
        var list = FlowList()
        list.update([through, direct])
        // Whether each of some walks found a step to go to.
        func walked(_ deltas: Int...) -> [Bool] { deltas.map { list.walk(by: $0) } }
        // From a path's own row, the first step forward is its source.
        #expect(walked(1) == [true])
        #expect(list.selected == .step(path: 0, step: 0))
        #expect(walked(1, 1, 1) == [true, true, true])
        #expect(list.selected == .step(path: 0, step: 3))
        #expect(walked(1) == [false], "the sink is the end of the path")
        #expect(list.selected == .step(path: 0, step: 3), "not the next path's row")
        #expect(walked(-1) == [true])
        #expect(list.selected == .step(path: 0, step: 2))
        list.select(1)
        #expect(walked(-1) == [false], "the source is its start")
        #expect(list.selected == .step(path: 0, step: 0))
        // On a path that is closed, walking opens it: backward from
        // its row is its sink.
        list.select(5)
        #expect(walked(-1) == [true])
        #expect(list.open == 1)
        #expect(list.opened == [0, 1], "walking into a path leaves the others open")
        #expect(list.selected == .step(path: 1, step: 1))
        #expect(list.selectedStep?.title == "Sink: Command execution")
        // With nothing found there is nowhere to walk.
        var empty = FlowList()
        let anywhere = empty.walk(by: 1)
        #expect(!anywhere)
    }

    @Test("When what was found changes, the selection stays on the path it was on if that path is still there")
    func updating() {
        var list = FlowList()
        list.update([through, direct])
        list.select(5)
        list.toggle()
        list.move(by: 2)
        #expect(list.selected == .step(path: 1, step: 1))
        #expect(list.opened == [0, 1])
        // Looked again, and the same two were found, the other way round.
        list.update([direct, through])
        #expect(list.open == 0)
        #expect(list.opened == [0, 1], "each path open before is open still")
        #expect(list.selected == .step(path: 0, step: 1), "the same step of the same path")
        // Looked again, and that path is gone.
        list.update([through])
        #expect(list.open == 0)
        #expect(list.selected == .path(0))
        list.update([])
        #expect(list.rows.isEmpty)
        #expect(list.open == nil)
        #expect(list.selected == nil)
    }

    @Test("The path the selection is in is the current one, and a step of any path can be gone straight to")
    func going() {
        var list = FlowList()
        #expect(list.current == nil)
        list.update([through, direct])
        #expect(list.current == 0)
        list.move(by: 2)
        #expect(list.current == 0, "on a step of the first path")
        // Straight to a hop of the path that is open.
        let went1 = list.select(path: 0, step: 2)
        #expect(went1)
        #expect(list.selected == .step(path: 0, step: 2))
        #expect(list.selectedStep?.title == "Calls run")
        // To a step of a path that is closed: it is opened.
        let went2 = list.select(path: 1, step: 1)
        #expect(went2)
        #expect(list.open == 1)
        #expect(list.selected == .step(path: 1, step: 1))
        #expect(list.current == 1)
        // The row of a closed path is in that path.
        list.select(0)
        #expect(list.selected == .path(0))
        #expect(list.current == 0)
        // There is no such step, and no such path: nothing moves.
        let went3 = list.select(path: 0, step: 4)
        #expect(!went3)
        let went4 = list.select(path: 2, step: 0)
        #expect(!went4)
        let went5 = list.select(path: 0, step: -1)
        #expect(!went5)
        #expect(list.selected == .path(0))
        #expect(list.opened == [0, 1], "going to a step opened its path, and closed none")
    }

    // MARK: What was said of paths

    private func reviewed(_ path: Flow.Path, _ verdict: Flow.Verdict, _ note: String = "") -> Flow.Path {
        var path = path
        path.review = Flow.Review(verdict: verdict, note: note)
        return path
    }

    @Test("A path that was reviewed says what was said of it")
    func reviewSaid() {
        #expect(through.reviewSaid == nil)
        #expect(reviewed(through, .fine, "checked first").reviewSaid == "fine: checked first")
        #expect(reviewed(through, .fix).reviewSaid == "needs fixing")
        #expect(reviewed(through, .fine).listedSummary == "2 hops, trust 0.48, fine")
        #expect(through.listedSummary == through.summary)
    }

    @Test("Once a path is reviewed the list splits in two: the new paths first, under a heading, then the reviewed")
    func sections() {
        var list = FlowList()
        let fine = reviewed(through, .fine)
        list.update([fine, direct])
        #expect(list.paths == [direct, fine], "new first, reviewed after")
        #expect(list.counts == FlowList.Counts(new: 1, reviewed: 1))
        #expect(list.rows == [
            .heading(.new), .path(0), .step(path: 0, step: 0), .step(path: 0, step: 1),
            .heading(.reviewed), .path(1),
        ])
        #expect(list.selected == .path(0), "a heading is never selected")
        list.move(by: 2)
        #expect(list.selected == .step(path: 0, step: 1))
        list.move(by: 1)
        #expect(list.selected == .path(1), "moving passes over a heading")
        list.move(by: -1)
        #expect(list.selected == .step(path: 0, step: 1))
        list.move(by: -100)
        #expect(list.selected == .path(0))
        list.select(4)
        #expect(list.selected == .path(0), "a heading cannot be chosen")

        // Nothing new: only the reviewed heading.
        list.update([fine])
        #expect(list.rows.first == .heading(.reviewed))
        #expect(list.selected == .path(0))
        // Nothing reviewed: no headings at all.
        list.update([through, direct])
        #expect(!list.rows.contains(.heading(.new)))
        #expect(list.counts == FlowList.Counts(new: 2, reviewed: 0))
    }

    @Test("Reviewing the path the selection is on keeps the selection on it, wherever it now is")
    func reviewingKeepsTheSelection() {
        var list = FlowList()
        list.update([through, direct])
        list.move(by: 2)
        #expect(list.selected == .step(path: 0, step: 1))
        list.update([reviewed(through, .fix, "soon"), direct])
        #expect(list.paths[1].review?.verdict == .fix)
        #expect(list.open == 1)
        #expect(list.selected == .step(path: 1, step: 1), "the same step of the same path, now among the reviewed")
    }

    // MARK: Against a change

    private func changed(_ path: Flow.Path, touched: Bool, new: Bool) -> Flow.Path {
        var path = path
        path.changed = Flow.Changed(touched: touched, new: new)
        return path
    }

    @Test("A path compared with a change says how it stands against it, and only those it touches are the change's")
    func againstAChange() {
        #expect(through.changedSaid == nil, "a look that was not compared says nothing")
        #expect(changed(through, touched: false, new: false).changedSaid == nil)
        #expect(changed(through, touched: true, new: false).changedSaid == "on changed lines")
        #expect(changed(through, touched: false, new: true).changedSaid == "new")
        #expect(changed(through, touched: true, new: true).changedSaid == "new, on changed lines")
        #expect(changed(through, touched: true, new: true).listedSummary == "2 hops, trust 0.48, new, on changed lines")

        let paths = [changed(through, touched: false, new: false), changed(direct, touched: true, new: false)]
        #expect(Flow.touchedByChange(paths).map(\.title) == [direct.title])
        #expect(Flow.touchedByChange([through, direct]).isEmpty, "paths not compared are not known to be touched")
    }

    // MARK: Asked of one function

    @Test("A look asked about one function says what was asked, and can be asked again by the function's name")
    func askedOfOneFunction() throws {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let asked = try decoder.decode(
            Flow.Asked.self,
            from: Data(#"{"what":"reaches","file":"store/db.py","function":"run_query","at":{"line":3,"column":4,"end_line":3,"end_column":13}}"#.utf8)
        )
        #expect(asked.said(2) == "What reaches run_query: 2 paths")
        #expect(asked.said(1) == "What reaches run_query: 1 path")
        #expect(asked.said(0) == "What reaches run_query: no paths")
        var goes = asked
        goes.what = .goes
        #expect(goes.said(3) == "Where run_query goes: 3 paths")
        goes.function = ""
        #expect(goes.said(0) == "Where this function goes: no paths")
        // Asked again, it is the function of that name nearest where it was.
        #expect(asked.again == Flow.Ask(what: .reaches, file: "store/db.py", line: 3, column: 4, name: "run_query"))
        #expect(goes.again == Flow.Ask(what: .goes, file: "store/db.py", line: 3, column: 4, name: nil), "one with no name is asked by its place")
    }
}
