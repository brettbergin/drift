import Foundation
import Testing
@testable import DriftCore

/// Architecture rules, as the shell asks the engine for them: a
/// folder's requirements of its paths are checked off to one side, and
/// what breaks one is read whole, said, and told from what broke one
/// before. What the engine finds is tested in the engine.
///
/// These need the packs' grammars built: `make grammars`.
@Suite("Architecture rules")
struct ArchRulesTests {
    private let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n"
    private let db = "def run_query(q):\n    cursor.execute(q)\n"
    private let rules = """
    [[mark]]
    name = "Login check"
    kind = "auth"
    symbols = ["require_login"]

    [[require]]
    name = "Logins are checked"
    from = "request"
    to = "sql"
    through = "auth"

    """

    private func open(_ folder: ScratchFolder) throws -> Workspace {
        let workspace = try Workspace.open(path: folder.path, in: Packs.session())
        try workspace.finishIndexing()
        return workspace
    }

    private func checked(_ workspace: Workspace) throws -> ArchRules.Progress {
        let check = try workspace.checkArchitecture()
        try check.wait()
        return try check.poll()
    }

    @Test("What breaks a requirement is read whole: where, what is said, and the path")
    func breaking() throws {
        let folder = try ScratchFolder(["app.py": app, "store/db.py": db, ".drift/flow.toml": rules])
        let found = try checked(open(folder))
        #expect(found.done)
        #expect(found.problems == [])
        #expect(found.requirements == [
            ArchRules.Requirement(name: "Logins are checked", from: "request", to: "sql", through: "auth", broken: 1),
        ])
        try #require(found.broken.count == 1)
        let broken = found.broken[0]
        #expect(broken.requirement == "Logins are checked")
        #expect(broken.file == "store/db.py")
        #expect(broken.at.start == TextPosition(line: 1, column: 4))
        #expect(broken.said == "Logins are checked: Flask request data at app.py:7 reaches here by calls, passing no auth")
        #expect(broken.path.steps.map(\.place) == ["app.py:7", "app.py:8", "store/db.py:2"])
        #expect(ArchRules.summary(of: found) == "1 architecture rule broken: Logins are checked")
    }

    @Test("A folder that requires nothing is checked at once, and nothing is said")
    func nothingRequired() throws {
        let folder = try ScratchFolder(["app.py": app, "store/db.py": db])
        let found = try checked(open(folder))
        #expect(found.done)
        #expect(found.broken.isEmpty)
        #expect(found.requirements.isEmpty)
        #expect(ArchRules.summary(of: found) == nil)
    }

    @Test("A name is marked as being for something, and the next check goes by it")
    func marking() throws {
        let folder = try ScratchFolder([
            "app.py": app.replacingOccurrences(of: "    q = request", with: "    check_user()\n    q = request"),
            "store/db.py": db,
            ".drift/flow.toml": rules,
        ])
        let workspace = try open(folder)
        #expect(try checked(workspace).broken.count == 1)
        let marked = try workspace.markForArchitecture("check_user", as: "auth")
        #expect(marked.changed)
        #expect(try checked(workspace).broken.isEmpty)
        #expect(workspace.flowRules().contains("[[mark]]\nname = \"check_user (marked auth)\"\nkind = \"auth\""))
    }

    @Test("A requirement is said in a few words")
    func requirementSaid() {
        #expect(ArchRules.Requirement(name: "x", from: "request", to: "sql", through: "auth", broken: 0).said
            == "every path from request to sql passes auth")
        #expect(ArchRules.Requirement(name: "x", from: "*", to: "eval", through: nil, broken: 2).said
            == "no path from any source to eval")
    }

    @Test("Whether a folder's own rules require anything")
    func requires() {
        #expect(ArchRules.requires(in: rules))
        #expect(ArchRules.requires(in: "  [[require]]  # handlers\n"))
        #expect(!ArchRules.requires(in: "[[mark]]\nname = \"x\"\n# [[require]]\n"))
        #expect(!ArchRules.requires(in: ""))
    }

    @Test("What breaks a rule now and did not before is told apart, by requirement and path")
    func newlyBroken() throws {
        let folder = try ScratchFolder(["app.py": app, "store/db.py": db, ".drift/flow.toml": rules])
        let found = try checked(open(folder))
        #expect(ArchRules.newlyBroken(found, before: nil).count == 1)
        #expect(ArchRules.newlyBroken(found, before: found).isEmpty)
        var none = found
        none.broken = []
        #expect(ArchRules.newlyBroken(found, before: none).count == 1)
        #expect(ArchRules.newlyBroken(none, before: found).isEmpty)
    }

    @Test("What is broken is listed, each going to where it is")
    func listed() throws {
        let folder = try ScratchFolder(["app.py": app, "store/db.py": db, ".drift/flow.toml": rules])
        let found = try checked(open(folder))
        #expect(ArchRules.rows(of: found).map(\.title) == ["Logins are checked"])
        #expect(ArchRules.rows(of: found).map(\.detail) == ["store/db.py:2   Flask request data at app.py:7 reaches here by calls, passing no auth"])
    }
}
