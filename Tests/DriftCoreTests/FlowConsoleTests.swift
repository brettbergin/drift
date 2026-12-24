import Foundation
import Testing
@testable import DriftCore

/// The Flow Console's side of the shell: what the engine says of
/// everything that sets what flow looks for (`flow.config`), the
/// changes the console asks of it (`flow.config_edit`), and what the
/// console works out to show.
///
/// The engine tests need the packs' grammars built: `make grammars`.
@Suite("Flow Console")
struct FlowConsoleTests {
    @Test func examplesDescribeOneUnambiguousCall() {
        #expect(FlowConsole.Example("db.run_query(q)")?.generalized == "*.run_query")
        for source in ["db.connect().run_query(q)", "a(b())", "a(x); b(y)", "a("] {
            #expect(FlowConsole.Example(source) == nil)
        }
    }

    private static let rules = """
    # Rules for this folder.
    disable = ["Template rendering"]   # too noisy here

    [[sink]]
    name = "Our own shell"
    kind = "command"
    symbols = ["run_shell"]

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

    private func open(_ files: [String: String]) throws -> (Workspace, ScratchFolder) {
        let folder = try ScratchFolder(files)
        let workspace = try Workspace.open(path: folder.path, in: Packs.session())
        return (workspace, folder)
    }

    private static func read(_ folder: ScratchFolder, _ path: String) -> String {
        (try? String(contentsOf: folder.url.appendingPathComponent(path), encoding: .utf8)) ?? ""
    }

    // MARK: The engine

    @Test("The configuration says every rule with where it is from, what is off, and what the folder requires")
    func config() throws {
        let (workspace, folder) = try open(["app.py": "x = 1\n", ".drift/flow.toml": Self.rules])
        defer { withExtendedLifetime(folder) {} }
        let config = try workspace.flowConfig()
        #expect(config.exists)
        #expect(!config.version.isEmpty)
        #expect(config.disable == ["Template rendering"])
        let shell = try #require(config.rules.first { $0.name == "Our own shell" })
        #expect(shell.as == .sink)
        #expect(shell.from == "folder")
        #expect(shell.symbols == ["run_shell"])
        #expect(shell.on)
        #expect(shell.argument == nil)
        #expect(!shell.builds)
        #expect(!config.servers)
        let flask = try #require(config.rules.first { $0.name == "Flask request data" })
        #expect(flask.from == "pack")
        #expect(flask.language == "python")
        #expect(flask.as == .source)
        #expect(config.rules.contains { $0.name == "Template rendering" && !$0.on })
        #expect(config.requirements == [
            FlowConfig.Requirement(name: "Logins are checked", from: "request", to: "sql", through: "auth", by: "call"),
        ])
        #expect(config.look == config.usual)
        #expect(config.most.limit >= config.usual.limit)
        #expect(FlowConsole.languages(of: config).contains("python"))
    }

    @Test("An edit changes the file an entry at a time, keeps what a person wrote, and says the new version")
    func edit() throws {
        let (workspace, folder) = try open(["app.py": "x = 1\n", ".drift/flow.toml": Self.rules])
        let before = try workspace.flowConfig()
        let edited = try workspace.editFlowConfig([.disable("Flask request data"), .look(.depth, 3), .tests(true)], version: before.version)
        #expect(edited.changed)
        #expect(edited.version != before.version)
        let text = Self.read(folder, ".drift/flow.toml")
        #expect(text.contains("# Rules for this folder."))
        #expect(text.contains("# too noisy here"))
        let after = try workspace.flowConfig()
        #expect(after.version == edited.version)
        #expect(after.disable == ["Template rendering", "Flask request data"])
        #expect(after.look.depth == 3)
        #expect(after.lookSet == ["depth": 3])
        #expect(after.tests)
        #expect(after.rules.contains { $0.name == "Flask request data" && !$0.on })
        // And back.
        try workspace.editFlowConfig([.enable("Flask request data"), .look(.depth, nil)], version: after.version)
        let back = try workspace.flowConfig()
        #expect(back.disable == ["Template rendering"])
        #expect(back.look == back.usual)
    }

    @Test("A sink's argument and whether it builds a command are written and said, and the servers switch is set")
    func sinkAndServers() throws {
        let (workspace, folder) = try open(["app.py": "x = 1\n", ".drift/flow.toml": Self.rules])
        let before = try workspace.flowConfig()
        let shell = FlowConfig.RuleEntry(name: "Our own shell", kind: "command", symbols: ["run_shell"], argument: 1, builds: true)
        try workspace.editFlowConfig([.put(.sink, shell, was: "Our own shell"), .servers(true)], version: before.version)
        let text = Self.read(folder, ".drift/flow.toml")
        #expect(text.contains("argument = 1"))
        #expect(text.contains("builds = true"))
        #expect(text.contains("servers = true"))
        let after = try workspace.flowConfig()
        #expect(after.servers)
        let ours = try #require(after.rules.first { $0.name == "Our own shell" })
        #expect(ours.argument == 1)
        #expect(ours.builds)
        #expect(FlowConfig.RuleEntry(ours) == shell)
        // A pack's SQL sink says the argument it judges.
        #expect(after.rules.contains { $0.as == .sink && $0.from == "pack" && $0.argument == 0 })
        // Taken out again.
        let plain = FlowConfig.RuleEntry(name: "Our own shell", kind: "command", symbols: ["run_shell"])
        try workspace.editFlowConfig([.put(.sink, plain, was: "Our own shell"), .servers(false)], version: after.version)
        let back = try workspace.flowConfig()
        #expect(!back.servers)
        #expect(back.rules.first { $0.name == "Our own shell" }.map { ($0.argument, $0.builds) } ?? (9, true) == (nil, false))
        #expect(!Self.read(folder, ".drift/flow.toml").contains("argument"))
    }

    @Test("A pack's rule is overridden by a copy of it in the folder, which then takes its place")
    func override() throws {
        let (workspace, folder) = try open(["app.py": "x = 1\n"])
        defer { withExtendedLifetime(folder) {} }
        let config = try workspace.flowConfig()
        #expect(!config.exists)
        #expect(config.version == "")
        let flask = try #require(config.rules.first { $0.name == "Flask request data" && $0.language == "python" })
        try workspace.editFlowConfig([FlowConsole.override(flask)], version: config.version)
        let after = try workspace.flowConfig()
        #expect(after.exists)
        let pack = try #require(after.rules.first { $0.name == "Flask request data" && $0.from == "pack" && $0.language == "python" })
        #expect(pack.overridden)
        let own = try #require(after.rules.first { $0.name == "Flask request data" && $0.isFolders })
        #expect(own.language == "python")
        #expect(own.query == flask.query)
        #expect(own.symbols == flask.symbols)
    }

    @Test("Rules and rules are added, changed, and taken out")
    func rulesAndRequirements() throws {
        let (workspace, folder) = try open(["app.py": "x = 1\n", ".drift/flow.toml": Self.rules])
        var config = try workspace.flowConfig()
        try workspace.editFlowConfig([
            .put(.source, FlowConfig.RuleEntry(name: "The queue", kind: "queue", symbols: ["take"])),
            .put(.sink, FlowConfig.RuleEntry(name: "Our shell", kind: "command", symbols: ["run_shell", "sh"]), was: "Our own shell"),
            .require(FlowConfig.RequirementEntry(name: "No queue to shell", from: "queue", to: "command")),
        ], version: config.version)
        config = try workspace.flowConfig()
        #expect(config.rules.contains { $0.name == "The queue" && $0.as == .source && $0.isFolders })
        #expect(config.rules.contains { $0.name == "Our shell" && $0.symbols == ["run_shell", "sh"] })
        #expect(!config.rules.contains { $0.name == "Our own shell" })
        #expect(config.requirements.map(\.name) == ["Logins are checked", "No queue to shell"])
        #expect(FlowConsole.sentence(config.requirements[1]) == "No path from queue to command")
        try workspace.editFlowConfig([.remove(.source, "The queue"), .unrequire("No queue to shell")], version: config.version)
        config = try workspace.flowConfig()
        #expect(!config.rules.contains { $0.name == "The queue" })
        #expect(config.requirements.map(\.name) == ["Logins are checked"])
        #expect(Self.read(folder, ".drift/flow.toml").contains("# Rules for this folder."))
    }

    @Test("An edit to a file changed since it was read is refused, and changes nothing")
    func stale() throws {
        let (workspace, folder) = try open(["app.py": "x = 1\n", ".drift/flow.toml": Self.rules])
        let config = try workspace.flowConfig()
        try folder.write(Self.rules + "# by hand\n", to: ".drift/flow.toml")
        #expect {
            try workspace.editFlowConfig([.disable("Flask request data")], version: config.version)
        } throws: { error in
            guard case let EngineError.command(code, _) = error else { return false }
            return code == "changed"
        }
        #expect(Self.read(folder, ".drift/flow.toml") == Self.rules + "# by hand\n")
    }

    @Test("A rule is tried before it is written: where it would find its places, and why it cannot")
    func tried() throws {
        let (workspace, folder) = try open(["app.py": "import os\n\ndef go():\n    os.system('ls')\n    take()\n"])
        defer { withExtendedLifetime(folder) {} }
        try workspace.finishIndexing()
        let found = try workspace.tryFlowRule(as: .source, language: "python", query: nil, symbols: ["take"])
        #expect(found.problem == nil)
        #expect(found.places.map(\.file) == ["app.py"])
        #expect(found.places.first?.line == 4)
        #expect(found.places.first?.text.contains("take()") == true)
        let nothing = try workspace.tryFlowRule(as: .sink, language: "python", query: nil, symbols: [])
        #expect(nothing.places == [])
        #expect(nothing.problem != nil)
        #expect(Self.read(folder, ".drift/flow.toml") == "", "nothing is written")
    }

    @Test("Each path that has been reviewed is listed with its verdict and note")
    func reviewed() throws {
        let reviews = """
        [[path]]
        fingerprint = "abc123"
        verdict = "fix"
        note = "check the id"
        title = "Flask request data to SQL execution"

        """
        let (workspace, folder) = try open(["app.py": "x = 1\n", ".drift/flow-reviews.toml": reviews])
        defer { withExtendedLifetime(folder) {} }
        let config = try workspace.flowConfig()
        #expect(config.reviews.fix == 1)
        #expect(config.reviews.paths == [
            FlowConfig.Reviewed(fingerprint: "abc123", title: "Flask request data to SQL execution", verdict: .fix, note: "check the id"),
        ])
    }

    @Test("What a look could not read is refused, and changes nothing")
    func refused() throws {
        let (workspace, folder) = try open(["app.py": "x = 1\n", ".drift/flow.toml": Self.rules])
        #expect {
            try workspace.editFlowConfig([.put(.sink, FlowConfig.RuleEntry(name: "Nothing", kind: "sql"))])
        } throws: { error in
            guard case let EngineError.command(code, _) = error else { return false }
            return code == "bad_rules"
        }
        #expect(Self.read(folder, ".drift/flow.toml") == Self.rules)
    }

    // MARK: What the console works out

    private static func rule(
        _ name: String, _ role: FlowConfig.Role, kind: String = "k", language: String? = "python",
        from: String = "pack", on: Bool = true, overridden: Bool = false
    ) -> FlowConfig.Rule {
        FlowConfig.Rule(as: role, name: name, kind: kind, language: language, symbols: ["f"], from: from, on: on, overridden: overridden)
    }

    @Test("Rules are grouped by language and then by table, a folder's of every language last, and filtered by what is typed")
    func groups() {
        let rules = [
            Self.rule("SQL", .sink, kind: "sql"),
            Self.rule("Request", .source, kind: "request"),
            Self.rule("Mine", .sink, language: nil, from: "folder"),
            Self.rule("Fetch", .source, language: "javascript"),
            Self.rule("Check", .mark, kind: "auth"),
        ]
        let groups = FlowConsole.groups(rules)
        #expect(groups.map(\.title) == [
            "javascript · Sources", "python · Sources", "python · Sinks", "python · Marks", "Every language · Sinks",
        ])
        #expect(groups[2].rules.map(\.name) == ["SQL"])
        #expect(FlowConsole.groups(rules, filter: "SQ").map(\.title) == ["python · Sinks"])
        #expect(FlowConsole.groups(rules, filter: "python auth").flatMap(\.rules).map(\.name) == ["Check"])
        #expect(FlowConsole.groups(rules, filter: "folder").flatMap(\.rules).map(\.name) == ["Mine"])
        #expect(FlowConsole.groups(rules, filter: "nothing like it") == [])
    }

    @Test("A row says a rule's kind, framework, where it is from, and whether the folder overrides it")
    func detail() {
        var rule = Self.rule("SQL", .sink, kind: "sql")
        rule.framework = "sqlite3"
        #expect(FlowConsole.detail(of: rule) == "sql · sqlite3 · pack")
        rule.overridden = true
        #expect(FlowConsole.detail(of: rule) == "sql · sqlite3 · pack · overridden by this folder")
        #expect(FlowConsole.detail(of: Self.rule("Mine", .mark, kind: "auth", from: "folder")) == "auth · this folder's")
        var shell = Self.rule("Shell", .sink, kind: "command", from: "folder")
        shell.argument = 0
        #expect(FlowConsole.detail(of: shell) == "command · this folder's · judges argument 0")
        shell.builds = true
        #expect(FlowConsole.detail(of: shell) == "command · this folder's · judges argument 0 · builds a command")
    }

    @Test("A name switched off that no rule has is listed, to be taken out, once")
    func strays() throws {
        let (workspace, folder) = try open([
            "app.py": "x = 1\n", ".drift/flow.toml": "disable = [\"No such rule\", \"SQL execution\", \"No such rule\"]\n",
        ])
        defer { withExtendedLifetime(folder) {} }
        #expect(FlowConsole.strays(try workspace.flowConfig()) == ["No such rule"])
    }

    @Test("A rule is said as a sentence")
    func sentence() {
        #expect(FlowConsole.sentence(FlowConfig.Requirement(name: "n", from: "request", to: "sql", through: "auth"))
            == "Paths from request to sql pass auth")
        #expect(FlowConsole.sentence(FlowConfig.Requirement(name: "n", from: "*", to: "command")) == "No path from any source to command")
    }

    @Test("New names are ones no source, sink or rule has yet")
    func names() throws {
        var config = try Self.decode(Self.answer)
        #expect(FlowConsole.newName(.source, in: config) == "New source")
        config.rules.append(Self.rule("New source", .source, from: "folder"))
        config.rules.append(Self.rule("New source 2", .source, from: "folder"))
        #expect(FlowConsole.newName(.source, in: config) == "New source 3")
        #expect(FlowConsole.newRequirementName(in: config) == "New rule 2")
        #expect(FlowConsole.symbols(from: " a, b.c ,, *.d ") == ["a", "b.c", "*.d"])
    }

    @Test("A rule's ends are chosen from the kinds and names of the rules in force, and anything")
    func choices() throws {
        let config = try Self.decode(Self.answer)
        #expect(FlowConsole.choices(.source, in: config) == ["*", "request", "Flask request data"])
        #expect(FlowConsole.choices(.sink, in: config) == ["*", "sql", "SQL execution"])
        #expect(FlowConsole.choices(.mark, in: config) == ["*"])
    }

    @Test("The side counts the rules in force, the rules and what violates them, and the reviews")
    func counts() throws {
        let config = try Self.decode(Self.answer)
        #expect(FlowConsole.count(of: .rules, in: config) == "2")
        #expect(FlowConsole.count(of: .requirements, in: config) == "1")
        #expect(FlowConsole.count(of: .requirements, in: config, broken: 3) == "1 · 3 violated")
        #expect(FlowConsole.count(of: .reviews, in: config) == "3")
        #expect(FlowConsole.count(of: .overview, in: config) == nil)
        #expect(FlowConsole.count(of: .look, in: config) == nil)
    }

    @Test("The overview says the file, the languages, the rules, the last look, the rules, and the reviews")
    func overview() throws {
        let config = try Self.decode(Self.answer)
        #expect(FlowConsole.overview(config, found: nil, broken: nil) == [
            "Rules of this folder: /f/.drift/flow.toml",
            "Languages: python",
            "Rules: 2 on, 1 off, 0 of this folder's own",
            "No look has been made yet: Flow > Find Flows",
            "Rules: 1, not checked yet, 1 naming what no rule is",
            "Reviewed: 2 fine, 1 to fix",
            "Tests are left out",
        ])
        let found = Flow.Progress(done: true, cancelled: false, files: 4, read: 4, paths: [], truncated: true, problems: [], testsLeftOut: 2)
        let lines = FlowConsole.overview(config, found: found, broken: 0)
        #expect(lines[3] == "Last look: 0 paths in 4 files, 2 test files left out, stopped at a bound")
        #expect(lines[4] == "Rules: 1, all holding, 1 naming what no rule is")
    }

    @Test("Bounds are kept between the least and the most each may be")
    func clamp() throws {
        let config = try Self.decode(Self.answer)
        #expect(FlowConsole.clamp(-4, .depth, in: config) == 0)
        #expect(FlowConsole.clamp(0, .each, in: config) == 1)
        #expect(FlowConsole.clamp(99, .depth, in: config) == 32)
        #expect(FlowConsole.clamp(7, .limit, in: config) == 7)
    }

    @Test("The edits are written as the engine reads them")
    func encoded() throws {
        func json(_ edit: FlowConfig.Edit) throws -> String {
            let encoder = JSONEncoder()
            encoder.outputFormatting = .sortedKeys
            encoder.keyEncodingStrategy = .convertToSnakeCase
            return String(decoding: try encoder.encode(edit), as: UTF8.self)
        }
        #expect(try json(.disable("a")) == #"{"name":"a","op":"disable"}"#)
        #expect(try json(.look(.each, nil)) == #"{"bound":"each","op":"look"}"#)
        #expect(try json(.look(.each, 3)) == #"{"bound":"each","op":"look","value":3}"#)
        #expect(try json(.tests(false)) == #"{"op":"tests","value":false}"#)
        #expect(try json(.servers(true)) == #"{"on":true,"op":"servers"}"#)
        #expect(try json(.put(.sink, FlowConfig.RuleEntry(name: "n", kind: "k", symbols: ["s"], argument: 0, builds: true)))
            == #"{"as":"sink","op":"put","rule":{"argument":0,"builds":true,"kind":"k","name":"n","symbols":["s"]}}"#)
        #expect(try json(.remove(.mark, "m")) == #"{"as":"mark","name":"m","op":"remove"}"#)
        #expect(try json(.put(.sink, FlowConfig.RuleEntry(name: "n", kind: "k", symbols: ["s"]), was: "o"))
            == #"{"as":"sink","op":"put","rule":{"kind":"k","name":"n","symbols":["s"]},"was":"o"}"#)
        #expect(try json(.require(FlowConfig.RequirementEntry(name: "r", from: "a", to: "b")))
            == #"{"op":"require","requirement":{"from":"a","name":"r","to":"b"}}"#)
    }

    // MARK: An answer, as the engine gives one

    private static let answer = """
    {"path": "/f/.drift/flow.toml", "exists": true, "version": "0123456789abcdef", "problem": null,
     "disable": ["Template rendering"], "tests": false, "servers": false,
     "look": {"depth": 8, "returns": 4, "each": 3, "limit": 500}, "look_set": {},
     "usual": {"depth": 8, "returns": 4, "each": 3, "limit": 500},
     "most": {"depth": 32, "returns": 32, "each": 20, "limit": 5000},
     "rules": [
      {"as": "source", "name": "Flask request data", "kind": "request", "framework": "flask", "language": "python",
       "symbols": [], "query": "(x) @source", "defined": null, "from": "pack", "on": true, "overridden": false, "argument": null, "builds": false},
      {"as": "sink", "name": "SQL execution", "kind": "sql", "framework": null, "language": "python",
       "symbols": ["execute"], "query": null, "defined": null, "from": "pack", "on": true, "overridden": false, "argument": null, "builds": false},
      {"as": "sink", "name": "Template rendering", "kind": "template", "framework": null, "language": "python",
       "symbols": ["render"], "query": null, "defined": null, "from": "pack", "on": false, "overridden": false, "argument": null, "builds": false}
     ],
     "requirements": [{"name": "New rule", "from": "request", "to": "sql", "through": "auth", "message": null, "unknown": ["auth"]}],
     "reviews": {"fine": 2, "fix": 1, "problem": null},
     "reviews_path": "/f/.drift/flow-reviews.toml", "problems": []}
    """

    private static func decode(_ text: String) throws -> FlowConfig {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(FlowConfig.self, from: Data(text.utf8))
    }
}
