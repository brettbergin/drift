import Foundation
import Testing
@testable import DriftCore

/// A folder's own rules for flow, `.drift/flow.toml`, as the editor
/// changes them: a mark taken back, and a rule switched off and on.
/// What the file says besides is left as it is written.
@Suite("Flow, the folder's own rules as text")
struct FlowRulesTests {
    private static let written = """
    # Rules for this folder.
    disable = ["Template rendering"]   # too noisy here

    # Our own shell.
    [[sink]]
    name = "Our own shell"
    kind = "command"
    symbols = ["run_shell", "*.run_shell"]

    [[source]]
    name = "The queue"
    kind = "queue"
    language = "python"
    query = '''
    [
      (call function: (identifier) @f (#eq? @f "take"))
    ] @source
    '''

    [[sink]]
    name = "audit (marked)"
    kind = "marked"
    symbols = ["audit", "*.audit"]

    [[source]]
    name = "read_queue (marked)"
    kind = "marked"
    symbols = ["read_queue", "*.read_queue"]

    """

    // MARK: Marks

    @Test("The marks in a file are the rules that marking a name made, each a source or a sink")
    func marks() {
        #expect(FlowRules.marks(in: Self.written) == [
            FlowRules.Mark(rule: "audit (marked)", what: .sink),
            FlowRules.Mark(rule: "read_queue (marked)", what: .source),
        ])
        #expect(FlowRules.marks(in: "") == [])
        #expect(FlowRules.marks(in: "disable = []\n") == [])
        // What a person wrote is not a mark, whatever it is called.
        #expect(FlowRules.marks(in: "[[sink]]\nname = \"x (marked)\"\nkind = \"sql\"\nsymbols = [\"x\"]\n") == [])
    }

    @Test("A mark is said by the name that was marked")
    func said() {
        #expect(FlowRules.Mark(rule: "audit (marked)", what: .sink).name == "audit")
        #expect(FlowRules.Mark(rule: "db.run (marked)", what: .source).name == "db.run")
        #expect(FlowRules.Mark(rule: "renamed by hand", what: .source).name == "renamed by hand")
        // A mark of one definition says where that is.
        let one = FlowRules.Mark(rule: "run (marked at store/db.py:12)", what: .sink)
        #expect(one.name == "run")
        #expect(one.place == "store/db.py:12")
        #expect(FlowRules.Mark(rule: "audit (marked)", what: .sink).place == nil)
    }

    @Test("Taking a mark back takes its rule out, and leaves the rest of the file as it is written")
    func removing() throws {
        let without = try #require(FlowRules.removing(FlowRules.Mark(rule: "audit (marked)", what: .sink), from: Self.written))
        #expect(without == Self.written.replacingOccurrences(
            of: "[[sink]]\nname = \"audit (marked)\"\nkind = \"marked\"\nsymbols = [\"audit\", \"*.audit\"]\n\n", with: ""
        ))
        #expect(FlowRules.marks(in: without) == [FlowRules.Mark(rule: "read_queue (marked)", what: .source)])
        // The last rule of the file, and the blank line that set it off.
        let neither = try #require(FlowRules.removing(FlowRules.Mark(rule: "read_queue (marked)", what: .source), from: without))
        #expect(neither.hasSuffix("] @source\n'''\n"), "\(neither.suffix(40))")
        #expect(neither.contains("# Our own shell.\n[[sink]]\nname = \"Our own shell\""))
        #expect(neither.contains("disable = [\"Template rendering\"]   # too noisy here"))
        #expect(FlowRules.marks(in: neither) == [])
    }

    @Test("A mark of one definition is read, and taken back with the line that ties it to the definition")
    func definitions() {
        let tied = "[[sink]]\nname = \"run (marked at store/db.py:12)\"\nkind = \"marked\"\nsymbols = [\"run\", \"*.run\"]\ndefined = { file = \"store/db.py\", line = 11 }\n"
        let text = "disable = []\n\n" + tied + "\n[[sink]]\nname = \"run (marked)\"\nkind = \"marked\"\nsymbols = [\"run\", \"*.run\"]\n"
        let one = FlowRules.Mark(rule: "run (marked at store/db.py:12)", what: .sink)
        #expect(FlowRules.marks(in: text) == [one, FlowRules.Mark(rule: "run (marked)", what: .sink)])
        #expect(FlowRules.removing(one, from: text) == text.replacingOccurrences(of: tied + "\n", with: ""))
    }

    @Test("A mark that is not there is not taken back; nor is a source by the name of a sink")
    func notThere() {
        #expect(FlowRules.removing(FlowRules.Mark(rule: "other (marked)", what: .sink), from: Self.written) == nil)
        #expect(FlowRules.removing(FlowRules.Mark(rule: "audit (marked)", what: .source), from: Self.written) == nil)
        #expect(FlowRules.removing(FlowRules.Mark(rule: "Our own shell", what: .sink), from: Self.written) == nil, "not a mark")
    }

    @Test("A file that held only a mark is empty without it; and a comment under a mark stays")
    func edges() {
        let only = "[[sink]]\nname = \"audit (marked)\"\nkind = \"marked\"\nsymbols = [\"audit\", \"*.audit\"]\n"
        #expect(FlowRules.removing(FlowRules.Mark(rule: "audit (marked)", what: .sink), from: only) == "")
        // What is written under a rule and above the next may be about
        // the next: it stays.
        let commented = only + "\n# The queue is ours.\n[[source]]\nname = \"q\"\nkind = \"queue\"\nsymbols = [\"q\"]\n"
        #expect(
            FlowRules.removing(FlowRules.Mark(rule: "audit (marked)", what: .sink), from: commented)
                == "# The queue is ours.\n[[source]]\nname = \"q\"\nkind = \"queue\"\nsymbols = [\"q\"]\n"
        )
        // A line in a query that starts as a table does is not one.
        let query = "[[source]]\nname = \"q (marked)\"\nkind = \"marked\"\nlanguage = \"python\"\nquery = '''\n[[sink]]\n'''\n\n[[sink]]\nname = \"s\"\nkind = \"sql\"\nsymbols = [\"s\"]\n"
        #expect(
            FlowRules.removing(FlowRules.Mark(rule: "q (marked)", what: .source), from: query)
                == "[[sink]]\nname = \"s\"\nkind = \"sql\"\nsymbols = [\"s\"]\n"
        )
    }

    // MARK: Switching a rule off and on

    @Test("The rules a file switches off are the names in its `disable`")
    func disabled() {
        #expect(FlowRules.disabled(in: Self.written) == ["Template rendering"])
        #expect(FlowRules.disabled(in: "") == [])
        #expect(FlowRules.disabled(in: "disable = [\n  \"a\",  # one\n  'b',\n]\n") == ["a", "b"])
        // A `disable` that belongs to a rule is not the file's.
        #expect(FlowRules.disabled(in: "[[sink]]\nname = \"x\"\ndisable = [\"y\"]\n") == [])
    }

    @Test("Switching a rule off adds its name to `disable`, and on takes it out; the line's comment stays")
    func switching() throws {
        let off = try FlowRules.setting("SQL execution", off: true, in: Self.written)
        #expect(off == Self.written.replacingOccurrences(
            of: "disable = [\"Template rendering\"]   # too noisy here",
            with: "disable = [\"Template rendering\", \"SQL execution\"]   # too noisy here"
        ))
        #expect(FlowRules.disabled(in: off) == ["Template rendering", "SQL execution"])
        #expect(try FlowRules.setting("SQL execution", off: false, in: off) == Self.written)
        let none = try FlowRules.setting("Template rendering", off: false, in: Self.written)
        #expect(none == Self.written.replacingOccurrences(
            of: "disable = [\"Template rendering\"]   # too noisy here", with: "disable = []   # too noisy here"
        ))
        #expect(try FlowRules.setting("SQL execution", off: true, in: none) == Self.written.replacingOccurrences(
            of: "disable = [\"Template rendering\"]   # too noisy here", with: "disable = [\"SQL execution\"]   # too noisy here"
        ))
        // The first of several, and one in the middle.
        let three = "disable = [\"a\", \"b\", \"c\"]\n"
        #expect(try FlowRules.setting("a", off: false, in: three) == "disable = [\"b\", \"c\"]\n")
        #expect(try FlowRules.setting("b", off: false, in: three) == "disable = [\"a\", \"c\"]\n")
        #expect(try FlowRules.setting("c", off: false, in: three) == "disable = [\"a\", \"b\"]\n")
    }

    @Test("What is as it was asked to be is left alone")
    func already() throws {
        #expect(try FlowRules.setting("Template rendering", off: true, in: Self.written) == Self.written)
        #expect(try FlowRules.setting("SQL execution", off: false, in: Self.written) == Self.written)
        #expect(try FlowRules.setting("SQL execution", off: false, in: "") == "")
    }

    @Test("A file with no `disable` is given one, above its rules, where a key of the file itself has to be")
    func first() throws {
        #expect(try FlowRules.setting("SQL execution", off: true, in: "") == "disable = [\"SQL execution\"]\n")
        let rules = "# Our own shell.\n[[sink]]\nname = \"Our own shell\"\nkind = \"command\"\nsymbols = [\"run_shell\"]\n"
        #expect(try FlowRules.setting("SQL execution", off: true, in: rules) == "disable = [\"SQL execution\"]\n\n" + rules)
        // Under what the file says of itself, and over the comment
        // that is a rule's.
        let headed = "# Rules for this folder.\n\n" + rules
        #expect(
            try FlowRules.setting("SQL execution", off: true, in: headed)
                == "# Rules for this folder.\n\ndisable = [\"SQL execution\"]\n\n" + rules
        )
        // A file of comments alone, with no line ending: set off from
        // them, so that they are not read as being about it.
        #expect(try FlowRules.setting("a", off: true, in: "# nothing yet") == "# nothing yet\n\ndisable = [\"a\"]\n")
    }

    @Test("A `disable` written a name to a line keeps its layout, and each line its comment")
    func manyLines() throws {
        let tall = "disable = [\n    \"a\",  # one\n    \"b\",  # two\n]\n\n[[sink]]\nname = \"s\"\nkind = \"sql\"\nsymbols = [\"s\"]\n"
        #expect(
            try FlowRules.setting("c", off: true, in: tall)
                == tall.replacingOccurrences(of: "    \"b\",  # two\n", with: "    \"b\",  # two\n    \"c\",\n")
        )
        #expect(try FlowRules.setting("a", off: false, in: tall) == tall.replacingOccurrences(of: "    \"a\",  # one\n", with: ""))
        #expect(try FlowRules.setting("b", off: false, in: tall) == tall.replacingOccurrences(of: "    \"b\",  # two\n", with: ""))
        // The last of them written with no comma after it is given one
        // before another follows.
        let bare = "disable = [\n  \"a\"\n]\n"
        #expect(try FlowRules.setting("b", off: true, in: bare) == "disable = [\n  \"a\",\n  \"b\",\n]\n")
    }

    @Test("A name is written so that it reads back as itself, whatever is in it")
    func quoting() throws {
        let odd = "Say \"hi\" \\ there"
        let text = try FlowRules.setting(odd, off: true, in: "")
        #expect(text == "disable = [\"Say \\\"hi\\\" \\\\ there\"]\n")
        #expect(FlowRules.disabled(in: text) == [odd])
        #expect(try FlowRules.setting(odd, off: false, in: text) == "disable = []\n")
    }

    @Test("A `disable` that cannot be read is not written over")
    func unreadable() {
        #expect(throws: FlowRules.Unreadable.self) { try FlowRules.setting("a", off: true, in: "disable = \"all\"\n") }
        #expect(throws: FlowRules.Unreadable.self) { try FlowRules.setting("a", off: true, in: "disable = [\"a\n") }
        #expect(throws: FlowRules.Unreadable.self) { try FlowRules.setting("a", off: true, in: "disable = [1, 2]\n") }
    }
}
