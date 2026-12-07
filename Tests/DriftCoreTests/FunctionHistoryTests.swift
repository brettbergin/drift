import Foundation
import Testing
@testable import DriftCore

/// Path archaeology as the shell has it: a function's versions along a
/// slider, and where a flow's path came in. What git and the look find
/// is tested in the engine; here, that the shell reads it and says it.
///
/// The engine's parts need the packs' grammars built: `make grammars`.
@Suite("Function history")
struct FunctionHistoryTests {
    private final class Kept {
        var things: [AnyObject] = []
    }

    private let kept = Kept()

    private static let utc = TimeZone(identifier: "UTC")!

    private static func commit(_ id: String, _ subject: String) -> Git.Commit {
        Git.Commit(id: id, parents: [], author: "Ada", email: "ada@example.com", time: 1_767_323_045, refs: [], subject: subject)
    }

    private static let versions: [Git.Version] = [
        Git.Version(commit: nil, path: "web.py", line: 9, lines: [
            Git.VersionLine(text: "def handle(x):", came: false),
            Git.VersionLine(text: "    return x or 0", came: true),
        ], gone: 1),
        Git.Version(commit: commit("c3c3c3c3c3", "Take x as it is"), path: "web.py", line: 9, lines: [
            Git.VersionLine(text: "def handle(x):", came: false),
            Git.VersionLine(text: "    return x", came: true),
        ], gone: 2),
        Git.Version(commit: commit("b2b2b2b2b2", "Move handle"), path: "web.py", line: 9, lines: [
            Git.VersionLine(text: "def handle(x):", came: true),
        ], movedFrom: Git.Moved(path: "app.py", line: 4)),
        Git.Version(commit: commit("a1a1a1a1a1", "First"), path: "app.py", line: 4, lines: [
            Git.VersionLine(text: "def handle(x):", came: true),
        ], born: true),
    ]

    @Test("The slider runs from the oldest version to the newest, and starts at the newest")
    func slider() {
        var history = FunctionHistory(name: "handle", newestFirst: Self.versions)
        #expect(history.versions.map { $0.commit?.subject ?? "now" } == ["First", "Move handle", "Take x as it is", "now"])
        #expect(history.count == "4 of 4")
        #expect(history.title(in: Self.utc) == "Not committed yet")
        #expect(history.detail == "1 line written, 1 taken out   web.py:10")
        let further = history.move(by: 1)
        #expect(!further, "no further than the newest")
        let back = history.move(by: -1)
        #expect(back)
        #expect(history.title(in: Self.utc) == "c3c3c3c  Ada  2026-01-02  Take x as it is")
        #expect(history.detail == "1 line written, 2 taken out   web.py:10")
        history.move(by: -1)
        #expect(history.detail == "Moved here from app.py:5   web.py:10")
        history.position = -5
        #expect(history.count == "1 of 4")
        #expect(history.detail == "First written   app.py:5")
    }

    @Test("Each version is colored as a text of its own, in the language of the file it was in, a line at a time")
    func colored() {
        var history = FunctionHistory(name: "handle", newestFirst: Self.versions)
        #expect(history.colors(of: 0).isEmpty, "nothing is colored until it is asked")
        var asked: [String] = []
        history.color { text, path in
            asked.append("\(path): \(text)")
            // "def" at the start of each version, and "return" on its
            // second line, counted from the start of the whole.
            var stretches = [SyntaxStretch(range: 0..<3, role: .keyword)]
            if let second = text.range(of: "\n    return") {
                let start = text.utf16.distance(from: text.utf16.startIndex, to: second.lowerBound) + 5
                stretches.append(SyntaxStretch(range: start..<start + 6, role: .keyword))
            }
            return stretches
        }
        // Oldest first, each once, in the file it was in.
        #expect(asked == [
            "app.py: def handle(x):", "web.py: def handle(x):", "web.py: def handle(x):\n    return x",
            "web.py: def handle(x):\n    return x or 0",
        ])
        // The newest, at the slider's right: one line, then the next.
        #expect(history.colors(of: 0) == [SyntaxStretch(range: 0..<3, role: .keyword)])
        #expect(history.colors(of: 1) == [SyntaxStretch(range: 4..<10, role: .keyword)])
        #expect(history.colors(of: 2).isEmpty, "no such line")
        history.position = 0
        #expect(history.colors(of: 0) == [SyntaxStretch(range: 0..<3, role: .keyword)])
        #expect(history.colors(of: 1).isEmpty)
    }

    @Test("A version is colored by the grammar of its file's language")
    func coloredByGrammar() throws {
        let session = try Packs.session()
        var history = FunctionHistory(name: "handle", newestFirst: Self.versions)
        history.color { text, path in (try? session.syntaxRoles(of: text, like: path)) ?? [] }
        #expect(history.colors(of: 0).contains(SyntaxStretch(range: 0..<3, role: .keyword)), "\(history.colors(of: 0))")
        #expect(history.colors(of: 1).contains(SyntaxStretch(range: 4..<10, role: .keyword)), "\(history.colors(of: 1))")
    }

    @Test("Its function is the innermost one the caret is in, and its lines are its first to its last")
    func function() {
        let outline = [
            OutlineSymbol(
                name: "Store", kind: "class", depth: 0, line: 0, column: 6,
                start: TextPosition(line: 0, column: 0), end: TextPosition(line: 6, column: 0)
            ),
            OutlineSymbol(
                name: "get", kind: "method", depth: 1, line: 1, column: 8,
                start: TextPosition(line: 1, column: 4), end: TextPosition(line: 3, column: 0)
            ),
            OutlineSymbol(
                name: "Intro", kind: "heading", depth: 0, line: 0, column: 0,
                start: TextPosition(line: 0, column: 0), end: TextPosition(line: 9, column: 0)
            ),
        ]
        let inner = FunctionHistory.function(around: TextPosition(line: 2, column: 3), in: outline)
        #expect(inner?.name == "get")
        #expect(inner.map(FunctionHistory.lines(of:)) == 1...2)
        #expect(FunctionHistory.function(around: TextPosition(line: 4, column: 0), in: outline)?.name == "Store")
        #expect(FunctionHistory.function(around: TextPosition(line: 7, column: 0), in: outline) == nil)
    }

    @Test("A function's history is asked of git, through a file's new name")
    func asked() throws {
        let fixture = try GitFixture()
        let (session, workspace) = try fixture.session()
        kept.things += [fixture, session, workspace]
        let git = session.git
        try fixture.write("app.py", "import os\n\ndef handle(x):\n    return x\n")
        try fixture.commit("first")
        try fixture.git("mv", "app.py", "web.py")
        try fixture.write("web.py", "import os\n\ndef handle(x):\n    return x or 0\n")
        try fixture.commit("renamed, and changed")
        var got: Result<[Git.Version], Git.Failure>?
        let request = try git.history(of: "web.py", lines: 2...3, named: "handle", as: nil, in: workspace) { got = $0 }
        try git.wait(for: request, timeout: 30)
        let versions = try #require(got).get()
        #expect(versions.map(\.path) == ["web.py", "app.py"])
        #expect(versions.map { $0.commit?.subject } == ["renamed, and changed", "first"])
        #expect(versions.last?.born == true)
        #expect(versions.first?.lines.map(\.came) == [false, true])
    }

    // MARK: Where a path came in

    @Test("Where a path came in is said in a line")
    func originSaid() {
        let commit = Self.commit("d4d4d4d4d4", "Search the store")
        #expect(Flow.Origin(done: false).said() == "Looking back through the commits")
        #expect(Flow.Origin(done: false, searched: 40, checked: 3).said() == "Looking back through 40 commits: read the folder at 3")
        #expect(Flow.Origin(done: true, uncommitted: true).said() == "This path came in with changes not yet committed")
        #expect(
            Flow.Origin(done: true, searched: 9, checked: 5, commit: commit, before: "c").said(in: Self.utc)
                == "This path came in with d4d4d4d by Ada on 2026-01-02: Search the store"
        )
        #expect(
            Flow.Origin(done: true, commit: commit, first: true).said(in: Self.utc)
                == "This path came in with the first commit d4d4d4d by Ada on 2026-01-02: Search the store"
        )
        #expect(Flow.Origin(done: true, problems: ["git was not found"]).said() == "git was not found")
    }

    @Test("Where a path came in is asked of the engine, which halves the commits")
    func origin() throws {
        let fixture = try GitFixture()
        let session = try Packs.session()
        try session.git.configure(environment: fixture.environment)
        let safe = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return q\n"
        try fixture.write("app.py", safe)
        try fixture.write("store/db.py", "def run_query(q):\n    cursor.execute(q)\n")
        try fixture.commit("the store")
        try fixture.write("app.py", safe.replacingOccurrences(of: "return q", with: "return db.run_query(q)"))
        let risky = try fixture.commit("search the store")
        try fixture.write("README", "more\n")
        try fixture.commit("a readme")
        let workspace = try Workspace.open(path: fixture.root, in: session)
        kept.things += [fixture, session, workspace]
        try workspace.finishIndexing()
        let look = try workspace.lookForFlows()
        try look.wait()
        let path = try #require(try look.poll().paths.first)
        let origin = try look.findOrigin(of: path)
        try origin.wait()
        let found = try origin.poll()
        #expect(found.done)
        #expect(found.commit?.id == risky)
        #expect(found.commit?.author == "Ada")
        #expect(found.searched == 4, "the fixture's own first commit, and these three")
        #expect(!found.uncommitted)
        try origin.cancel()
        try origin.cancel()
    }
}
