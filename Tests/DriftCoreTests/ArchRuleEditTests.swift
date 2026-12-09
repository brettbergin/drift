import Foundation
import Testing
@testable import DriftCore

/// A folder's marks and requirements as the Settings window reads and
/// changes them: in the text of `.drift/flow.toml`, with everything a
/// person wrote there that was not changed left as it is written.
@Suite("Architecture rules as text")
struct ArchRuleEditTests {
    private typealias Mark = ArchRuleEdit.Mark
    private typealias Requirement = ArchRuleEdit.Requirement

    private let rules = """
    # Our rules.
    disable = ["Template rendering"]

    [[sink]]
    name = "Our own shell"
    kind = "command"
    symbols = ["run_shell"]

    # Who is asking.
    [[mark]]
    name = "Login check"   # the decorator too
    kind = "auth"
    symbols = ["require_login", "*.require_login"]

    [[mark]]
    name = "Guarded"
    kind = "auth"
    language = "python"
    query = \"\"\"
    (decorated_definition
      (decorator (identifier) @d (#eq? @d "login_required"))) @mark
    \"\"\"

    # What we hold to.
    [[require]]
    name = "Handlers check the login before the database"
    from = "request"      # sources
    to = "sql"
    through = "auth"
    message = "call require_login first"

    [[require]]
    name = "Nothing reaches eval"
    from = "*"
    to = "eval"

    """

    private let login = Mark(name: "Login check", kind: "auth", symbols: ["require_login", "*.require_login"])
    private let guarded = Mark(name: "Guarded", kind: "auth", symbols: [], hasQuery: true)
    private let handlers = Requirement(
        name: "Handlers check the login before the database", from: "request", to: "sql", through: "auth",
        message: "call require_login first"
    )
    private let eval = Requirement(name: "Nothing reaches eval", from: "*", to: "eval")

    // MARK: Reading

    @Test("The marks and the requirements are read in the order they are written, a query's brackets and all")
    func reads() {
        #expect(ArchRuleEdit.marks(in: rules) == [login, guarded])
        #expect(ArchRuleEdit.requirements(in: rules) == [handlers, eval])
        #expect(ArchRuleEdit.marks(in: "") == [])
        #expect(ArchRuleEdit.requirements(in: "tests = true\n") == [])
    }

    @Test("A requirement with no through is one that lets no path go, and is read so")
    func noThrough() {
        #expect(ArchRuleEdit.requirements(in: rules)[1].through == nil)
        #expect(ArchRuleEdit.requirements(in: rules)[1].message == nil)
    }

    // MARK: Changing

    @Test("Changing a requirement writes over the values that changed, where they are, and nothing else")
    func changesRequirement() {
        var to = handlers
        to.to = "command"
        to.through = "Login check"
        let after = ArchRuleEdit.making(.changeRequirement(was: handlers, to: to), in: rules)
        let expected = rules
            .replacingOccurrences(of: "to = \"sql\"", with: "to = \"command\"")
            .replacingOccurrences(of: "through = \"auth\"", with: "through = \"Login check\"")
        #expect(after == expected)
        #expect(after.contains("from = \"request\"      # sources"), "a comment on a line stays")
    }

    @Test("Taking through or the message off a requirement takes the line out; giving one puts a line under its last")
    func throughAndMessage() {
        var to = handlers
        to.through = nil
        to.message = nil
        let without = ArchRuleEdit.making(.changeRequirement(was: handlers, to: to), in: rules)
        #expect(without == rules
            .replacingOccurrences(of: "through = \"auth\"\n", with: "")
            .replacingOccurrences(of: "message = \"call require_login first\"\n", with: ""))
        #expect(ArchRuleEdit.requirements(in: without)[0] == to)

        var passing = eval
        passing.through = "auth"
        let with = ArchRuleEdit.making(.changeRequirement(was: eval, to: passing), in: rules)
        #expect(with == rules.replacingOccurrences(of: "to = \"eval\"\n", with: "to = \"eval\"\nthrough = \"auth\"\n"))
    }

    @Test("Changing a mark leaves its comment, and a mark's query is never touched")
    func changesMark() {
        var to = login
        to.name = "Login"
        to.symbols = ["require_login"]
        let after = ArchRuleEdit.making(.changeMark(was: login, to: to), in: rules)
        #expect(after == rules
            .replacingOccurrences(of: "name = \"Login check\"   # the decorator too", with: "name = \"Login\"   # the decorator too")
            .replacingOccurrences(of: "symbols = [\"require_login\", \"*.require_login\"]", with: "symbols = [\"require_login\"]"))

        var named = guarded
        named.symbols = ["guard"]
        let both = ArchRuleEdit.making(.changeMark(was: guarded, to: named), in: rules)
        #expect(both.contains("(decorator (identifier) @d (#eq? @d \"login_required\"))) @mark\n\"\"\"\nsymbols = [\"guard\"]\n"))
        #expect(ArchRuleEdit.marks(in: both)[1] == named)
        // And taking its names away again leaves the query alone.
        #expect(ArchRuleEdit.making(.changeMark(was: named, to: guarded), in: both) == rules)
    }

    @Test("A change to an entry the file does not have changes nothing")
    func gone() {
        let other = Requirement(name: "Not here", from: "*", to: "*")
        #expect(ArchRuleEdit.making(.changeRequirement(was: other, to: eval), in: rules) == rules)
        #expect(ArchRuleEdit.making(.removeRequirement(other), in: rules) == rules)
        #expect(ArchRuleEdit.making(.removeMark(Mark(name: "No", kind: "x", symbols: [])), in: rules) == rules)
    }

    // MARK: Adding and taking out

    @Test("A mark is added under the last mark and a requirement under the last requirement, each set off by a blank line")
    func adds() {
        let escape = Mark(name: "Escaped", kind: "sanitize", symbols: ["escape"])
        let marked = ArchRuleEdit.making(.addMark(escape), in: rules)
        #expect(marked.contains("\"\"\"\n\n[[mark]]\nname = \"Escaped\"\nkind = \"sanitize\"\nsymbols = [\"escape\"]\n\n# What we hold to.\n[[require]]"))
        #expect(ArchRuleEdit.marks(in: marked) == [login, guarded, escape])

        let shell = Requirement(name: "Shell is escaped", from: "request", to: "command", through: "sanitize")
        let required = ArchRuleEdit.making(.addRequirement(shell), in: rules)
        #expect(required == rules + "\n[[require]]\nname = \"Shell is escaped\"\nfrom = \"request\"\nto = \"command\"\nthrough = \"sanitize\"\n")
        #expect(ArchRuleEdit.requirements(in: required) == [handlers, eval, shell])
    }

    @Test("The first entry of a file goes at its end, and makes a file of none")
    func first() {
        let mark = Mark(name: "Login check", kind: "auth", symbols: ["require_login"])
        let made = ArchRuleEdit.making(.addMark(mark), in: "")
        #expect(made == "[[mark]]\nname = \"Login check\"\nkind = \"auth\"\nsymbols = [\"require_login\"]\n")
        let after = ArchRuleEdit.making(.addRequirement(eval), in: "tests = true\n\n" + made)
        #expect(after == "tests = true\n\n" + made + "\n[[require]]\nname = \"Nothing reaches eval\"\nfrom = \"*\"\nto = \"eval\"\n")
    }

    @Test("Taking an entry out takes its lines and the blank line that set it off, and leaves a comment that is the next one's")
    func removes() {
        let after = ArchRuleEdit.making(.removeMark(guarded), in: rules)
        #expect(ArchRuleEdit.marks(in: after) == [login])
        #expect(after.contains("symbols = [\"require_login\", \"*.require_login\"]\n\n# What we hold to.\n[[require]]"))
        let last = ArchRuleEdit.making(.removeRequirement(eval), in: rules)
        #expect(last.hasSuffix("message = \"call require_login first\"\n"))
        #expect(ArchRuleEdit.requirements(in: last) == [handlers])
    }

    @Test("A name with a quote in it is written so that it is read back the same")
    func quoted() {
        let odd = Requirement(name: "No \"eval\" \\ ever", from: "*", to: "eval", message: "do\tnot")
        let after = ArchRuleEdit.making(.addRequirement(odd), in: "")
        #expect(ArchRuleEdit.requirements(in: after) == [odd])
    }

    @Test("A file whose lines end as Windows ends them keeps ending them so")
    func endings() {
        let windows = rules.replacingOccurrences(of: "\n", with: "\r\n")
        var to = eval
        to.to = "command"
        let after = ArchRuleEdit.making(.changeRequirement(was: eval, to: to), in: windows)
        #expect(after == windows.replacingOccurrences(of: "to = \"eval\"", with: "to = \"command\""))
    }

    // MARK: What cannot be written

    @Test("What the engine would refuse the file for is said: a mark that names nothing, a requirement with no end, two of a name")
    func problems() {
        #expect(ArchRuleEdit.problems(in: rules) == [])
        func said(_ change: ArchRuleEdit.Change) -> [String] {
            ArchRuleEdit.problems(in: ArchRuleEdit.making(change, in: rules))
        }
        #expect(said(.addMark(Mark(name: "New mark", kind: "auth", symbols: []))) == [
            "The mark \"New mark\" names nothing to call: give it a name, as require_login.",
        ])
        #expect(said(.addMark(Mark(name: " ", kind: "auth", symbols: ["a"]))) == ["A mark has no name."])
        #expect(said(.addMark(Mark(name: "M", kind: "", symbols: ["a"]))) == ["The mark \"M\" does not say what it is for."])
        #expect(said(.addRequirement(Requirement(name: "", from: "*", to: "*"))) == ["A requirement has no name."])
        #expect(said(.addRequirement(eval)) == ["Two requirements are called \"Nothing reaches eval\"."])
        #expect(said(.addRequirement(Requirement(name: "R", from: "", to: ""))) == [
            "The requirement \"R\" does not say where from.", "The requirement \"R\" does not say where to.",
        ])
    }

    // MARK: What can be chosen

    @Test("With no catalog to ask, the choices are the packs' kinds and what the folder's own rules add")
    func standardChoices() {
        let choices = ArchRuleEdit.choices(catalog: nil, text: rules)
        #expect(choices.sources == .init(kinds: ["argv", "browser", "environment", "file", "input", "request"], names: []))
        #expect(choices.sinks.kinds == ["command", "deserialize", "eval", "outbound", "path", "sql", "template"])
        #expect(choices.sinks.names == ["Our own shell"])
        #expect(choices.marks == .init(kinds: ["auth"], names: ["Guarded", "Login check"]))
    }

    @Test("With a catalog, the choices are its kinds and names, and a mark that waits for Apply is one already")
    func catalogChoices() throws {
        let json = """
        {"languages": [
          {"pack": "python", "family": "python",
           "sources": [{"name": "Flask request data", "kind": "request", "framework": "flask"}, {"name": "queue", "kind": "queue"}],
           "sinks": [{"name": "SQL execution", "kind": "sql"}],
           "marks": [{"name": "Login check", "kind": "auth"}]},
          {"pack": "go", "family": "go",
           "sources": [{"name": "HTTP request", "kind": "request"}],
           "sinks": [{"name": "SQL execution", "kind": "sql"}, {"name": "exec", "kind": "command"}]}
        ], "problems": []}
        """
        let catalog = try JSONDecoder().decode(Flow.Catalog.self, from: Data(json.utf8))
        let waiting = ArchRuleEdit.making(.addMark(Mark(name: "Escaped", kind: "sanitize", symbols: ["escape"])), in: "")
        let choices = ArchRuleEdit.choices(catalog: catalog, text: waiting)
        #expect(choices.sources == .init(kinds: ["queue", "request"], names: ["Flask request data", "HTTP request"]))
        #expect(choices.sinks == .init(kinds: ["command", "sql"], names: ["SQL execution", "exec"]))
        #expect(choices.marks == .init(kinds: ["auth", "sanitize"], names: ["Escaped", "Login check"]))
    }

    @Test("A new entry's name is one no other has")
    func names() {
        #expect(ArchRuleEdit.newName("New rule", among: []) == "New rule")
        #expect(ArchRuleEdit.newName("New rule", among: ["New rule", "New rule 2"]) == "New rule 3")
    }
}

/// What the Settings window says of how a folder's rules stand.
@Suite("Architecture rules, counted")
struct ArchRulesStandingTests {
    private func progress(_ broken: [Int]) -> ArchRules.Progress {
        ArchRules.Progress(requirements: broken.enumerated().map {
            ArchRules.Requirement(name: "R\($0.offset)", from: "*", to: "*", through: nil, broken: $0.element)
        })
    }

    @Test("How many rules are broken and by how many paths, or that all hold")
    func counted() {
        #expect(ArchRules.standing(of: progress([2, 0, 3]), requires: true, waiting: false) == "2 of 3 assertions are broken, in 5 places.")
        #expect(ArchRules.standing(of: progress([1]), requires: true, waiting: false) == "1 of 1 assertion is broken, in 1 place.")
        #expect(ArchRules.standing(of: progress([0, 0]), requires: true, waiting: false) == "All 2 assertions hold: nothing breaks one.")
        #expect(ArchRules.standing(of: progress([0]), requires: true, waiting: false) == "The 1 assertion holds: nothing breaks it.")
    }

    @Test("A count made before what waits for Apply says so, and a folder not checked or requiring nothing says that")
    func uncounted() {
        #expect(ArchRules.standing(of: progress([1, 0]), requires: true, waiting: true)
            == "1 of 2 assertions are broken, in 1 place. Counted before the changes that wait for Apply.")
        #expect(ArchRules.standing(of: nil, requires: true, waiting: false)
            == "Not checked yet: the rules are checked in a window with this folder in front.")
        #expect(ArchRules.standing(of: nil, requires: false, waiting: false) == "This folder requires nothing yet.")
        #expect(ArchRules.standing(of: nil, requires: false, waiting: true) == "Nothing is required yet: what is here waits for Apply.")
    }

    @Test("Beside a requirement: how many paths break it, by its name")
    func each() {
        let found = progress([0, 1, 4])
        #expect(ArchRules.standing(of: "R0", in: found) == "holds")
        #expect(ArchRules.standing(of: "R1", in: found) == "1 path breaks it")
        #expect(ArchRules.standing(of: "R2", in: found) == "4 paths break it")
        #expect(ArchRules.standing(of: "New rule", in: found) == "")
        #expect(ArchRules.standing(of: "R0", in: nil) == "")
    }
}
