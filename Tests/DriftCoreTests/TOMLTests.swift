import Foundation
import Testing
@testable import DriftCore

/// The part of TOML that drift's own config files use: tables, dotted
/// keys, strings, numbers, booleans, and arrays. What it does not read
/// is reported, with the line, and the rest of the file still applies.
@Suite("TOML")
struct TOMLTests {
    private func parse(_ text: String) -> TOMLDocument {
        TOMLDocument.parse(text)
    }

    @Test("Keys and values")
    func basics() {
        let document = parse("""
        # a comment
        name = "drift"   # and one after a value
        size = 14
        ratio = 0.85
        on = true
        off = false
        """)
        #expect(document["name"] == .string("drift"))
        #expect(document["size"] == .integer(14))
        #expect(document["ratio"] == .float(0.85))
        #expect(document["on"] == .boolean(true))
        #expect(document["off"] == .boolean(false))
        #expect(document["missing"] == nil)
        #expect(document.diagnostics.isEmpty)
        #expect(document.entries.map(\.path) == ["name", "size", "ratio", "on", "off"])
        #expect(document.entries.map(\.line) == [2, 3, 4, 5, 6])
    }

    @Test("Tables and dotted keys come to the same paths")
    func paths() {
        let document = parse("""
        top = 1
        pane.split_right = "cmd+d"
        "quoted key" = 2

        [pane]
        split_down = "cmd+shift+d"
        focus . left = "cmd+opt+left"

        [ file . recent ]
        limit = 10
        'literal' = 3
        """)
        #expect(document["top"] == .integer(1))
        #expect(document["pane.split_right"] == .string("cmd+d"))
        #expect(document["quoted key"] == .integer(2))
        #expect(document["pane.split_down"] == .string("cmd+shift+d"))
        #expect(document["pane.focus.left"] == .string("cmd+opt+left"))
        #expect(document["file.recent.limit"] == .integer(10))
        #expect(document["file.recent.literal"] == .integer(3))
        #expect(document.diagnostics.isEmpty)
    }

    @Test("Strings: escapes in double quotes, none in single quotes")
    func strings() {
        let document = parse(#"""
        plain = "a b"
        escaped = "tab\there \"quoted\" back\\slash \u00e9 \U0001F600 line\nbreak"
        literal = 'C:\path\to "it"'
        empty = ""
        hash = "not # a comment"
        """#)
        #expect(document["plain"] == .string("a b"))
        #expect(document["escaped"] == .string("tab\there \"quoted\" back\\slash \u{E9} \u{1F600} line\nbreak"))
        #expect(document["literal"] == .string(#"C:\path\to "it""#))
        #expect(document["empty"] == .string(""))
        #expect(document["hash"] == .string("not # a comment"))
        #expect(document.diagnostics.isEmpty)
    }

    @Test("Numbers")
    func numbers() {
        let document = parse("""
        a = +7
        b = -12
        c = 1_000_000
        d = 0xff
        e = 0o17
        f = 0b101
        g = -0.5
        h = 1e3
        i = 6.02e-2
        """)
        #expect(document["a"] == .integer(7))
        #expect(document["b"] == .integer(-12))
        #expect(document["c"] == .integer(1_000_000))
        #expect(document["d"] == .integer(255))
        #expect(document["e"] == .integer(15))
        #expect(document["f"] == .integer(5))
        #expect(document["g"] == .float(-0.5))
        #expect(document["h"] == .float(1000))
        #expect(document["i"] == .float(0.0602))
        #expect(document.diagnostics.isEmpty)
    }

    @Test("Arrays, on one line or several")
    func arrays() {
        let document = parse("""
        fonts = ["JetBrainsMono NF", 'Menlo']
        sizes = [12, 14, 16,]
        empty = []
        spread = [
            "one",   # the first
            "two, with a comma and a ] in it",
            "three"
        ]
        after = 1
        """)
        #expect(document["fonts"] == .array([.string("JetBrainsMono NF"), .string("Menlo")]))
        #expect(document["sizes"] == .array([.integer(12), .integer(14), .integer(16)]))
        #expect(document["empty"] == .array([]))
        #expect(document["spread"] == .array([.string("one"), .string("two, with a comma and a ] in it"), .string("three")]))
        #expect(document["after"] == .integer(1))
        #expect(document.entries.first { $0.path == "spread" }?.line == 4)
        #expect(document.entries.first { $0.path == "after" }?.line == 9)
        #expect(document.diagnostics.isEmpty)
    }

    @Test("What cannot be read is reported with its line, and the rest still applies")
    func mistakes() {
        let document = parse("""
        good = 1
        no equals sign
        = 3
        bad value = maybe
        unclosed = "never ends
        trailing = 1 2
        also good = 2
        key with spaces = 4
        """)
        #expect(document["good"] == .integer(1))
        #expect(document["also good"] == nil, "a bare key cannot have a space in it")
        #expect(document.diagnostics.map(\.line) == [2, 3, 4, 5, 6, 7, 8])
        #expect(document.entries.map(\.path) == ["good"])
    }

    @Test("A key given twice keeps its first value")
    func duplicates() {
        let document = parse("""
        key = 1
        key = 2
        [table]
        key = 3
        [table]
        other = 4
        table.key = 5
        """)
        #expect(document["key"] == .integer(1))
        #expect(document["table.key"] == .integer(3))
        #expect(document["table.other"] == .integer(4))
        #expect(document.diagnostics.map(\.line) == [2])
    }

    @Test("The parts of TOML drift does not read say so", arguments: [
        ("a = \"\"\"\nmany\nlines\n\"\"\"", 1),
        ("a = '''\nmany\n'''", 1),
        ("a = { b = 1 }", 1),
        ("a = 1979-05-27", 1),
        ("a = 07:32:00", 1),
        ("[[servers]]\nname = \"x\"", 1),
    ])
    func unsupported(text: String, line: Int) {
        let document = parse(text + "\nok = 1\n")
        #expect(document.diagnostics.first?.line == line)
        #expect(document["a"] == nil)
        #expect(document["servers.name"] == nil)
        #expect(document["name"] == nil, "what follows an array of tables is not put somewhere else")
    }

    @Test("After something unsupported that spans lines, reading picks up again at the next table")
    func recovery() {
        let document = parse("""
        [[servers]]
        name = "x"

        [editor]
        size = 14
        """)
        #expect(document["editor.size"] == .integer(14))
        #expect(document.diagnostics.count == 1)
    }

    @Test("Nothing, and only comments, are nothing")
    func empty() {
        #expect(parse("").entries.isEmpty)
        #expect(parse("\n\n# just this\n   \n").entries.isEmpty)
        #expect(parse("# just this").diagnostics.isEmpty)
    }

    @Test("Windows line endings and a byte order mark are not part of anything")
    func lineEndings() {
        let document = parse("\u{FEFF}a = 1\r\nb = \"two\"\r\n")
        #expect(document["a"] == .integer(1))
        #expect(document["b"] == .string("two"))
        #expect(document.diagnostics.isEmpty)
    }

    @Test("A bad escape, a number too large, and an array that never closes")
    func badValues() {
        let document = parse("""
        a = "bad \\q escape"
        b = 99999999999999999999999999
        c = [1, 2
        d = 3
        """)
        #expect(document["a"] == nil)
        #expect(document["b"] == nil)
        #expect(document["c"] == nil)
        #expect(document.diagnostics.map(\.line) == [1, 2, 3])
    }
}
