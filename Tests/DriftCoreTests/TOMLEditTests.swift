import Foundation
import Testing
@testable import DriftCore

/// Changing one value of a TOML file as text: how the Settings window
/// writes a config file and leaves the rest of it as its owner wrote it.
@Suite("TOMLEdit")
struct TOMLEditTests {
    private func set(_ path: String, _ value: TOMLValue?, in text: String) -> String {
        TOMLEdit.set(path, to: value, in: text)
    }

    @Test("A value is written as a file would write it, and reads back as itself", arguments: [
        TOMLValue.string("plain"), .string("with \"quotes\" and \\ and\ttab\nline"), .string(""), .string("# not a comment"),
        .integer(0), .integer(-12), .float(0.92), .float(1), .float(-0.5), .boolean(true), .boolean(false),
        .array([]), .array([.string("clangd"), .string("--offset-encoding=utf-8")]), .array([.integer(1), .array([.boolean(true)])]),
    ])
    func written(value: TOMLValue) {
        #expect(TOMLValue.read(value.written) == value, "\(value.written)")
        #expect(TOMLDocument.parse("key = \(value.written)")["key"] == value)
    }

    @Test("What is not a value reads as none")
    func notAValue() {
        #expect(TOMLValue.read("strict") == nil)
        #expect(TOMLValue.read("") == nil)
        #expect(TOMLValue.read("1\nother = 2") == nil)
        #expect(TOMLValue.read("\"strict\"") == .string("strict"))
        #expect(TOMLValue.read("12") == .integer(12))
    }

    @Test("A setting in no file makes the file: its table, then the key")
    func fromNothing() {
        #expect(set("editor.soft_wrap", .boolean(true), in: "") == "[editor]\nsoft_wrap = true\n")
    }

    @Test("A value that is there is written over where it is, and the rest of the file is as it was")
    func replaces() {
        let text = """
        # my settings

        [editor]
        soft_wrap = false   # as I like it

        [git]
        enabled = true
        """
        #expect(set("editor.soft_wrap", .boolean(true), in: text) == text.replacingOccurrences(of: "= false ", with: "= true "))
        #expect(set("git.enabled", .boolean(false), in: text) == text.replacingOccurrences(of: "enabled = true", with: "enabled = false"))
    }

    @Test("A value written as a dotted key is written over as one")
    func dotted() {
        #expect(set("editor.soft_wrap", .boolean(true), in: "editor.soft_wrap = false\n") == "editor.soft_wrap = true\n")
        let nested = "[servers.pyright.settings.python]\nanalysis.typeCheckingMode = \"basic\" # for now\n"
        #expect(
            set("servers.pyright.settings.python.analysis.typeCheckingMode", .string("strict"), in: nested)
                == "[servers.pyright.settings.python]\nanalysis.typeCheckingMode = \"strict\" # for now\n"
        )
    }

    @Test("A string with a # or a = in it is written over whole")
    func awkwardStrings() {
        #expect(set("a.b", .string("x"), in: "[a]\nb = \"one # two = three\" # real\n") == "[a]\nb = \"x\" # real\n")
        #expect(set("a.b", .integer(2), in: "[a]\n\"b\" = 'lit # eral'\n") == "[a]\n\"b\" = 2\n")
    }

    @Test("An array that goes on over lines is written over whole")
    func arrays() {
        let text = """
        [servers.clangd]
        command = [
          "clangd",   # the program
          "--background-index",
        ]  # how it starts
        other = 1
        """
        let changed = set("servers.clangd.command", .array([.string("clangd")]), in: text)
        #expect(changed == "[servers.clangd]\ncommand = [\"clangd\"]  # how it starts\nother = 1")
        #expect(set("servers.clangd.command", nil, in: text) == "[servers.clangd]\nother = 1")
    }

    @Test("A new key goes at the end of the table it belongs to, before the blank line under it")
    func addsToTable() {
        let text = "[editor]\nsoft_wrap = true\n\n[git]\nenabled = false\n"
        #expect(
            set("editor.other", .integer(3), in: text) == "[editor]\nsoft_wrap = true\nother = 3\n\n[git]\nenabled = false\n"
        )
        #expect(set("git.other", .integer(3), in: text) == "[editor]\nsoft_wrap = true\n\n[git]\nenabled = false\nother = 3\n")
        #expect(set("editor.other", .integer(3), in: "[editor]") == "[editor]\nother = 3")
    }

    @Test("A key under a table that is there with a shorter name is written with the rest of its name")
    func longestTable() {
        let text = "[servers.pyright]\ncommand = [\"pyright\"]\n"
        #expect(
            set("servers.pyright.settings.python.venv", .string("x"), in: text)
                == "[servers.pyright]\ncommand = [\"pyright\"]\nsettings.python.venv = \"x\"\n"
        )
        let two = "[servers]\n\n[servers.pyright.settings]\na = 1\n"
        #expect(set("servers.pyright.settings.b", .integer(2), in: two) == "[servers]\n\n[servers.pyright.settings]\na = 1\nb = 2\n")
    }

    @Test("A key with no table of its own gets one at the end of the file, a blank line after what is there")
    func newTable() {
        #expect(
            set("updates.check", .boolean(false), in: "[editor]\nsoft_wrap = true\n")
                == "[editor]\nsoft_wrap = true\n\n[updates]\ncheck = false\n"
        )
        #expect(set("updates.check", .boolean(false), in: "# nothing yet") == "# nothing yet\n\n[updates]\ncheck = false\n")
        #expect(
            set("features.todo.item", .string("Task"), in: "[editor]\nsoft_wrap = true\n\n\n")
                == "[editor]\nsoft_wrap = true\n\n[features.todo]\nitem = \"Task\"\n"
        )
    }

    @Test("A key that is in no table goes above the first table, also an array of tables")
    func topLevel() {
        #expect(set("tests", .boolean(true), in: "") == "tests = true\n")
        #expect(set("tests", .boolean(true), in: "disable = []\n") == "disable = []\ntests = true\n")
        #expect(
            set("tests", .boolean(true), in: "[[sink]]\nname = \"Ours\"\n") == "tests = true\n\n[[sink]]\nname = \"Ours\"\n"
        )
        #expect(
            set("tests", .boolean(false), in: "tests = true\n\n[[sink]]\nname = \"Ours\"\n")
                == "tests = false\n\n[[sink]]\nname = \"Ours\"\n"
        )
    }

    @Test("Nothing is put in an array of tables")
    func arrayOfTables() {
        let text = "[[path]]\nfingerprint = \"3f0c\"\n"
        #expect(set("path.note", .string("x"), in: text) == "[[path]]\nfingerprint = \"3f0c\"\n\n[path]\nnote = \"x\"\n")
    }

    @Test("Taking a value out takes its line, and its table's when that was the table's last")
    func removes() {
        let text = "# mine\n\n[editor]\nsoft_wrap = true\n\n[git]\nenabled = false\nother = 1\n"
        #expect(set("editor.soft_wrap", nil, in: text) == "# mine\n\n[git]\nenabled = false\nother = 1\n")
        #expect(set("git.enabled", nil, in: text) == "# mine\n\n[editor]\nsoft_wrap = true\n\n[git]\nother = 1\n")
        #expect(set("git.other", nil, in: set("git.enabled", nil, in: text)) == "# mine\n\n[editor]\nsoft_wrap = true\n")
        #expect(set("editor.soft_wrap", nil, in: "[editor]\nsoft_wrap = true\n") == "")
        #expect(set("a", nil, in: "a = 1\nb = 2\n") == "b = 2\n")
    }

    @Test("Taking out what is not there, and setting what cannot be named, change nothing")
    func nothingToDo() {
        let text = "[editor]\nsoft_wrap = true\n"
        #expect(set("editor.other", nil, in: text) == text)
        #expect(set("", .integer(1), in: text) == text)
        #expect(set("editor..x", .integer(1), in: text) == text)
    }

    @Test("A key that is not a bare word is written in quotes")
    func quotedKeys() {
        let text = set("features.todo.my key", .integer(1), in: "")
        #expect(text == "[features.todo]\n\"my key\" = 1\n")
        #expect(TOMLDocument.parse(text)["features.todo.my key"] == .integer(1))
    }

    @Test("Whatever is set reads back, and what was there still does", arguments: [
        "", "# a comment\n", "[editor]\nsoft_wrap = true\n", "editor.soft_wrap = true",
        "[a]\nlist = [\n  1,\n  2,\n]\n\n[b]\nx = \"y\" # z\n", "x = 1\n\n[[t]]\ny = 2\n",
    ])
    func readsBack(text: String) {
        let before = TOMLDocument.parse(text)
        for (path, value) in [
            ("editor.soft_wrap", TOMLValue.boolean(false)), ("b.x", .string("new")), ("a.list", .array([.integer(9)])),
            ("fresh.table.key", .float(0.5)), ("top", .integer(4)),
        ] {
            let after = TOMLDocument.parse(set(path, value, in: text))
            #expect(after[path] == value, "\(path) in \(text.debugDescription)")
            for entry in before.entries where entry.path != path {
                #expect(after[entry.path] == entry.value, "\(entry.path) after setting \(path) in \(text.debugDescription)")
            }
            #expect(after.diagnostics.map(\.message) == before.diagnostics.map(\.message))
        }
    }
}
