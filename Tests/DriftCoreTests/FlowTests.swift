import Foundation
import Testing
@testable import DriftCore

/// Flow, as the shell asks the engine for it: a folder is looked
/// through off to one side, and what was found is asked for, written
/// out, and added to by marking names. What the engine finds is tested
/// in the engine; here, that the shell reads all of it.
///
/// These need the packs' grammars built: `make grammars`.
@Suite("Flow")
struct FlowTests {
    private let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n"
    private let db = "def run_query(q):\n    cursor.execute(q)\n"

    private func sample() throws -> ScratchFolder {
        try ScratchFolder(["app.py": app, "store/db.py": db, "notes.md": "request.args is a word here\n"])
    }

    private func open(_ folder: ScratchFolder) throws -> Workspace {
        let workspace = try Workspace.open(path: folder.path, in: Packs.session())
        try workspace.finishIndexing()
        return workspace
    }

    /// What a look through `workspace` finds, once it is done.
    private func found(in workspace: Workspace, _ bounds: Flow.Bounds = Flow.Bounds()) throws -> Flow.Progress {
        let look = try workspace.lookForFlows(bounds)
        try look.wait()
        return try look.poll()
    }

    @Test("A look through a folder finds the paths in it, and each is read whole")
    func looking() throws {
        let folder = try sample()
        let found = try found(in: open(folder))
        #expect(found.done)
        #expect(!found.cancelled)
        #expect(!found.truncated)
        #expect(found.files == 2, "the two a catalog can read")
        #expect(found.read == 2)
        #expect(found.problems == [])
        try #require(found.paths.count == 1)
        let path = found.paths[0]
        #expect(path.title == "Flask request data to SQL execution")
        #expect(path.summary == "1 hop, trust 0.90")
        #expect(path.steps.map(\.place) == ["app.py:7", "app.py:8", "store/db.py:2"])
        #expect(path.steps.map(\.title) == ["Source: Flask request data", "Calls run_query", "Sink: SQL execution"])
        #expect(path.steps.map(\.detail) == ["in search", "by import: the function of that name in the file it is imported from", "in run_query"])
        #expect(path.steps.map(\.text) == ["q = request.args.get('q')", "return db.run_query(q)", "cursor.execute(q)"])
        #expect(path.source.kind == "request")
        #expect(path.source.at == Flow.Place(line: 6, column: 8, endLine: 6, endColumn: 20))
        #expect(path.source.functionAt?.start == TextPosition(line: 5, column: 4), "where the function it is in is")
        #expect(path.sink.functionAt?.start == TextPosition(line: 0, column: 4))
        try #require(path.hops.count == 1)
        #expect(path.hops[0].kind == .calls)
        #expect(path.hops[0].from == "search")
        #expect(path.hops[0].toFile == "store/db.py")
        #expect(path.hops[0].toAt.start == TextPosition(line: 0, column: 4))
        #expect(path.hops[0].resolved == Flow.Resolved(how: "import", candidates: 1, sameFile: nil))
    }

    @Test("The top of a file and a function with no name are told apart")
    func whereAnEndIs() throws {
        let folder = try ScratchFolder([
            "top.py": "eval(input('? '))\n",
            "inside.py": "handler = lambda: eval(input('? '))\n",
        ])
        let found = try found(in: open(folder))
        try #require(found.paths.count == 2)
        let inside = found.paths[0]
        #expect(inside.source.file == "inside.py")
        #expect(inside.source.function == "", "in a function, which has no name")
        #expect(inside.source.functionAt?.start == TextPosition(line: 0, column: 10))
        #expect(inside.steps.first?.detail == "in a function with no name")
        let top = found.paths[1]
        #expect(top.source.function == nil, "in no function")
        #expect(top.source.functionAt == nil)
        #expect(top.steps.first?.detail == "at the top of the file")
    }

    @Test("How far to look is as asked")
    func bounds() throws {
        let folder = try sample()
        let workspace = try open(folder)
        #expect(try found(in: workspace, Flow.Bounds(depth: 0)).paths.isEmpty)
        #expect(try found(in: workspace, Flow.Bounds(depth: 1)).paths.count == 1)
        try folder.write("def a():\n    eval(request.args['a'])\n    exec(request.args['b'])\n", to: "more.py")
        try workspace.refresh()
        try workspace.finishIndexing()
        #expect(try found(in: workspace).paths.count == 4)
        let some = try found(in: workspace, Flow.Bounds(limit: 2))
        #expect(some.paths.count == 2)
        #expect(some.truncated)
    }

    @Test("What was found is written out as a report and as SARIF")
    func export() throws {
        let folder = try sample()
        let look = try open(folder).lookForFlows()
        try look.wait()
        let report = try look.export(as: .markdown)
        #expect(report.hasPrefix("# Flow: 1 path from a source to a sink\n"))
        #expect(report.contains("**Calls** `run_query`, `app.py:8`."))
        let sarif = try look.export(as: .sarif)
        let log = try #require(try JSONSerialization.jsonObject(with: Data(sarif.utf8)) as? [String: Any])
        #expect(log["version"] as? String == "2.1.0")
        let runs = try #require(log["runs"] as? [[String: Any]])
        #expect((runs.first?["results"] as? [Any])?.count == 1)
    }

    @Test("A name is marked as a source or a sink in the folder's own rules, and the next look goes by them")
    func marking() throws {
        let folder = try ScratchFolder(["app.py": "def handle(message):\n    audit(read_queue())\n"])
        let workspace = try open(folder)
        #expect(try found(in: workspace).paths.isEmpty)
        let marked = try workspace.markForFlow("read_queue", as: .source)
        #expect(marked.path == folder.path + "/.drift/flow.toml")
        #expect(marked.changed)
        #expect(try workspace.markForFlow("audit", as: .sink).changed)
        #expect(try !workspace.markForFlow("audit", as: .sink).changed, "it is marked already")
        let found = try found(in: workspace)
        #expect(found.paths.map(\.title) == ["read_queue (marked) to audit (marked)"])
        #expect(throws: EngineError.self) { try workspace.markForFlow("two words", as: .sink) }
    }

    @Test("What is looked for can be asked: each language's sources and sinks, with the folder's own rules over the packs'")
    func catalog() throws {
        let folder = try sample()
        try folder.write("disable = [\"Code evaluation\"]\n", to: ".drift/flow.toml")
        let catalog = try open(folder).flowCatalog()
        #expect(catalog.problems == [])
        #expect(catalog.languages.map(\.pack) == ["bash", "c", "cpp", "csharp", "go", "java", "javascript", "kotlin", "php", "python", "ruby", "rust", "swift", "tsx", "typescript"])
        let python = try #require(catalog.languages.first { $0.pack == "python" })
        #expect(python.family == "python")
        #expect(python.sinks.contains(Flow.Rule(name: "SQL execution", kind: "sql", framework: nil)))
        #expect(!python.sinks.contains { $0.name == "Code evaluation" })
        #expect(python.sources.contains(Flow.Rule(name: "Flask request data", kind: "request", framework: "flask")))
        #expect(catalog.languages.first { $0.pack == "tsx" }?.family == "javascript")
    }

    @Test("A folder's rules that cannot be read are said, and the packs' still apply")
    func problems() throws {
        let folder = try sample()
        try folder.write("[[sink]]\nname = \"Ours\"\n", to: ".drift/flow.toml")
        let found = try found(in: open(folder))
        #expect(found.paths.count == 1)
        #expect(found.problems.count == 1)
        #expect(found.problems.first?.hasPrefix(".drift/flow.toml: ") == true)
    }

    @Test("A look that is called off is gone, and calling it off again is nothing")
    func cancelling() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let look = try workspace.lookForFlows()
        try look.cancel()
        try look.cancel()
        #expect(throws: EngineError.self) { try look.poll() }
        // A folder has one look at a time: a second lets go of the first.
        let first = try workspace.lookForFlows()
        let second = try workspace.lookForFlows()
        #expect(first.id != second.id)
        #expect(throws: EngineError.self) { try first.poll() }
        try second.wait()
        #expect(try second.poll().done)
    }

    // MARK: The folder's own rules, changed from the editor

    @Test("A mark is taken back: the file is as it was before the name was marked, and the next look goes by that")
    func unmarking() throws {
        let folder = try ScratchFolder(["app.py": "def handle(message):\n    audit(read_queue())\n"])
        let before = "# Ours.\ndisable = [\"Template rendering\"]\n"
        try folder.write(before, to: ".drift/flow.toml")
        let workspace = try open(folder)
        #expect(workspace.flowMarks() == [])
        try workspace.markForFlow("read_queue", as: .source)
        let one = workspace.flowRules()
        try workspace.markForFlow("audit", as: .sink)
        #expect(workspace.flowMarks() == [
            FlowRules.Mark(rule: "read_queue (marked)", what: .source), FlowRules.Mark(rule: "audit (marked)", what: .sink),
        ])
        #expect(try found(in: workspace).paths.count == 1)
        #expect(try workspace.removeFlowMark(FlowRules.Mark(rule: "audit (marked)", what: .sink)))
        #expect(workspace.flowRules() == one, "as it was with the one mark")
        let found = try found(in: workspace)
        #expect(found.paths.isEmpty)
        #expect(found.problems == [], "what is left is still read")
        #expect(try workspace.removeFlowMark(FlowRules.Mark(rule: "read_queue (marked)", what: .source)))
        #expect(workspace.flowRules() == before)
        #expect(try !workspace.removeFlowMark(FlowRules.Mark(rule: "read_queue (marked)", what: .source)), "it is gone already")
        #expect(workspace.flowRules() == before)
    }

    @Test("A rule is switched off and on in the folder's own rules, and the engine reads what was written")
    func switching() throws {
        let folder = try sample()
        let workspace = try open(folder)
        #expect(workspace.flowRules() == "", "a folder with no rules of its own")
        #expect(workspace.flowRulesOff() == [])
        func sinks() throws -> [String] {
            let catalog = try workspace.flowCatalog()
            #expect(catalog.problems == [])
            return catalog.languages.first { $0.pack == "python" }?.sinks.map(\.name) ?? []
        }
        #expect(try sinks().contains("SQL execution"))
        #expect(try found(in: workspace).paths.count == 1)
        #expect(try workspace.setFlowRule("SQL execution", off: true))
        #expect(workspace.flowRules() == "disable = [\"SQL execution\"]\n")
        #expect(workspace.flowRulesOff() == ["SQL execution"])
        #expect(try !sinks().contains("SQL execution"))
        // What is switched off is still said, with what it is.
        #expect(try workspace.flowCatalog().disabled?.contains(
            Flow.Disabled(name: "SQL execution", language: "python", kind: "sql", framework: nil, as: .sink)
        ) == true)
        #expect(try found(in: workspace).paths.isEmpty)
        #expect(try !workspace.setFlowRule("SQL execution", off: true), "it is off already")
        #expect(try workspace.setFlowRule("Code evaluation", off: true))
        #expect(try !sinks().contains("Code evaluation"))
        #expect(try workspace.setFlowRule("SQL execution", off: false))
        #expect(workspace.flowRules() == "disable = [\"Code evaluation\"]\n")
        #expect(try sinks().contains("SQL execution"))
        #expect(try found(in: workspace).paths.count == 1)
        // A `disable` that cannot be read is left as it is.
        try folder.write("disable = \"all\"\n", to: ".drift/flow.toml")
        #expect(throws: FlowRules.Unreadable.self) { try workspace.setFlowRule("SQL execution", off: true) }
        #expect(workspace.flowRules() == "disable = \"all\"\n")
    }

    @Test("A mark asked for of the one definition is of that one, is told from a mark of the name, and is taken back")
    func markingOne() throws {
        let folder = try ScratchFolder([
            "app.py": "import db\n\n\ndef handle(message):\n    db.audit(read_queue())\n",
            "db.py": "def audit(what):\n    pass\n", "other.py": "def audit(what):\n    pass\n",
        ])
        let workspace = try open(folder)
        let marked = try workspace.markForFlow("audit", definedAt: Flow.Definition(file: "db.py", line: 0), as: .sink)
        #expect(marked.changed)
        #expect(marked.ofDefinition, "the engine marks the one definition, and says so")
        let mark = FlowRules.Mark(rule: "audit (marked at db.py:1)", what: .sink)
        #expect(workspace.flowMarks() == [mark])
        #expect(mark.name == "audit")
        #expect(mark.place == "db.py:1")
        // A mark of the name alone is another rule, and says nothing
        // of a definition.
        #expect(try !workspace.markForFlow("audit", as: .sink).ofDefinition)
        #expect(workspace.flowMarks().map(\.place) == ["db.py:1", nil])
        // The mark of the one definition is taken back whole, with
        // the line that ties it there.
        #expect(try workspace.removeFlowMark(mark))
        #expect(!workspace.flowRules().contains("defined"))
        #expect(workspace.flowMarks() == [FlowRules.Mark(rule: "audit (marked)", what: .sink)])
        #expect(try workspace.flowCatalog().problems == [])
    }

    @Test("What is said of a path is kept in the folder, and the look that was made says so when asked again")
    func reviewing() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let look = try workspace.lookForFlows()
        try look.wait()
        let found = try look.poll()
        try #require(found.paths.count == 1)
        let path = found.paths[0]
        #expect(path.review == nil)
        #expect(path.fingerprint?.count == 16)

        let said = try workspace.reviewFlow(path, as: .fine, note: "q is checked first")
        #expect(said.changed)
        #expect(said.path.hasSuffix(".drift/flow-reviews.toml"))
        let again = try look.poll()
        #expect(again.paths.first?.review == Flow.Review(verdict: .fine, note: "q is checked first"))

        #expect(try workspace.reviewFlow(path, as: nil).changed, "taken back")
        #expect(try look.poll().paths.first?.review == nil)
    }
}
