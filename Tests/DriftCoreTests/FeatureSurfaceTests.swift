import Foundation
import Testing
@testable import DriftCore

/// The code a request was refused with, or "ok".
private func outcome(_ answer: [String: Any]) -> String {
    if answer["ok"] as? Bool == true { return "ok" }
    return (answer["error"] as? [String: Any])?["code"] as? String ?? "no code"
}

private func result(_ answer: [String: Any]) -> [String: Any] {
    answer["result"] as? [String: Any] ?? [:]
}

/// What a feature can add besides commands, lists, and text: panels
/// that are trees, tables, and forms; a status item; marks on a
/// document's lines; and settings. All of it asked over the socket, as
/// a feature asks it.
@Suite("What a feature can show")
struct FeatureSurfaceTests {
    private static var kit: [String: Any] { [
        "id": "kit", "title": "Kit",
        "commands": [["id": "kit.go", "title": "Go"]],
        "panels": [
            ["id": "kit.tree", "title": "Tree", "kind": "tree"],
            ["id": "kit.table", "title": "Table", "kind": "table"],
            ["id": "kit.form", "title": "Form", "kind": "form"],
        ],
    ] }

    // MARK: Panels

    @Test("A panel can be a tree, a table, or a form, and each is given what it shows")
    func kinds() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        #expect(outcome(try client.ask("feature.register", Self.kit)) == "ok")
        #expect(outcome(try client.ask("panel.set", ["panel": "kit.tree", "items": [
            ["id": "src", "title": "src", "open": true, "children": [["title": "main.py", "detail": "2"]]],
            ["title": "README"],
        ]])) == "ok")
        #expect(outcome(try client.ask("panel.set", ["panel": "kit.table", "columns": ["Name", "Size"], "rows": [
            ["id": "a", "cells": ["a.py", "12"]], ["cells": ["b.py"]],
        ]])) == "ok")
        #expect(outcome(try client.ask("panel.set", ["panel": "kit.form", "submit": "Save", "fields": [
            ["id": "name", "label": "Name", "value": "x"],
            ["id": "loud", "label": "Loud", "kind": "check", "value": true],
            ["id": "size", "label": "Size", "kind": "choice", "options": ["small", "large"], "value": "large"],
        ]])) == "ok")
    }

    @Test("A panel given what is not its kind's, or what cannot be shown, is refused")
    func wrongContent() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        #expect(outcome(try client.ask("feature.register", Self.kit)) == "ok")
        let wrong: [[String: Any]] = [
            ["panel": "kit.tree", "text": "words"],
            ["panel": "kit.tree", "items": [["detail": "no title"]]],
            ["panel": "kit.tree", "items": [["title": "a", "children": [["id": "no title"]]]]],
            ["panel": "kit.table", "items": [["title": "a"]]],
            ["panel": "kit.table", "columns": ["Name"]],
            ["panel": "kit.table", "columns": ["Name"], "rows": [["cells": ["a", "more than there are columns"]]]],
            ["panel": "kit.table", "columns": [], "rows": []],
            ["panel": "kit.form", "items": []],
            ["panel": "kit.form", "fields": [["label": "no id"]]],
            ["panel": "kit.form", "fields": [["id": "a"], ["id": "a"]]],
            ["panel": "kit.form", "fields": [["id": "a", "kind": "slider"]]],
            ["panel": "kit.form", "fields": [["id": "a", "kind": "choice"]]],
            ["panel": "kit.form", "fields": [["id": "a", "kind": "choice", "options": ["x"], "value": "y"]]],
            ["panel": "kit.form", "fields": [["id": "a", "kind": "check", "value": "yes"]]],
        ]
        for args in wrong {
            #expect(outcome(try client.ask("panel.set", args)) == "bad_arguments", "\(args)")
        }
        let unknown = try client.ask("feature.register", [
            "id": "other", "panels": [["id": "other.p", "title": "P", "kind": "graph"]],
        ])
        #expect(outcome(unknown) == "bad_arguments", "a graph is not a kind yet")
    }

    // MARK: A status item

    @Test("A feature says what its status item reads, and saying nothing takes it away")
    func status() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        #expect(outcome(try client.ask("feature.register", Self.kit)) == "ok")
        #expect(outcome(try client.ask("status.set", ["feature": "kit", "text": "3 to do"])) == "ok")
        #expect(outcome(try client.ask("status.set", ["feature": "kit", "text": ""])) == "ok")
        #expect(outcome(try client.ask("status.set", ["feature": "kit"])) == "bad_arguments")
        #expect(outcome(try client.ask("status.set", ["feature": "nobody", "text": "x"])) == "no_such_feature")
        let other = try drift.client()
        #expect(outcome(try other.ask("status.set", ["feature": "kit", "text": "x"])) == "not_yours")
    }

    // MARK: Marks

    @Test("A feature marks lines of a document, and its marks go when it goes")
    func marks() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        #expect(outcome(try client.ask("feature.register", Self.kit)) == "ok")
        let doc = try #require(result(try client.ask("doc.new", ["text": "one\ntwo\nthree\n"]))["id"] as? Int)
        let told = drift.onQueue { drift.told }
        let set = try client.ask("marks.set", ["feature": "kit", "doc": doc, "marks": [
            ["line": 1, "note": "look here", "color": "red"],
        ]])
        #expect(outcome(set) == "ok")
        #expect(drift.onQueue { drift.told } > told, "the windows are told to look again")
        let listed = try #require(result(try client.ask("marks.list", ["doc": doc]))["marks"] as? [[String: Any]])
        #expect(listed.count == 1)
        #expect(listed.first?["owner"] as? String == "kit")
        #expect(listed.first?["line"] as? Int == 1)
        #expect(listed.first?["note"] as? String == "look here")
        #expect(listed.first?["color"] as? String == "red")

        // Only its own feature's, and only on a line there is.
        let other = try drift.client()
        #expect(outcome(try other.ask("marks.set", ["feature": "kit", "doc": doc, "marks": []])) == "not_yours")
        #expect(outcome(try other.ask("marks.set", ["doc": doc, "owner": "kit", "marks": []])) == "bad_arguments")
        #expect(outcome(try client.ask("marks.set", ["feature": "nobody", "doc": doc, "marks": []])) == "no_such_feature")
        #expect(outcome(try client.ask("marks.set", ["feature": "kit", "doc": doc, "marks": [["line": 99]]])) == "bad_arguments")

        // The feature goes: so do its marks.
        client.close()
        drift.wait("the feature's going") { drift.server.features.commands.isEmpty }
        let after = try #require(result(try other.ask("marks.list", ["doc": doc]))["marks"] as? [[String: Any]])
        #expect(after.isEmpty)
    }

    @Test("A feature that is taken away by its program has its marks taken away too")
    func marksUnregistered() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        #expect(outcome(try client.ask("feature.register", Self.kit)) == "ok")
        let doc = try #require(result(try client.ask("doc.new", ["text": "one\n"]))["id"] as? Int)
        #expect(outcome(try client.ask("marks.set", ["feature": "kit", "doc": doc, "marks": [["line": 0]]])) == "ok")
        #expect(outcome(try client.ask("feature.unregister", ["id": "kit"])) == "ok")
        let after = try #require(result(try client.ask("marks.list", ["doc": doc]))["marks"] as? [[String: Any]])
        #expect(after.isEmpty)
    }

    // MARK: Settings

    @Test("A feature is told its settings when it registers: none, if none are declared or written")
    func noSettings() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let registered = try client.ask("feature.register", Self.kit)
        #expect(outcome(registered) == "ok")
        #expect((result(registered)["settings"] as? [String: Any])?.isEmpty == true)
    }
}

extension FeatureSurfaceTests {
    // MARK: A form's button

    @Test("A form that is submitted is told to its feature, with what each field holds")
    func submitting() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        #expect(outcome(try client.ask("feature.register", Self.kit)) == "ok")
        #expect(drift.onQueue { drift.server.submit(["name": .string("x"), "loud": .bool(true)], in: "kit.form") })
        let event = try client.event()
        #expect(event["event"] as? String == "panel.submitted")
        #expect(event["panel"] as? String == "kit.form")
        let values = try #require(event["values"] as? [String: Any])
        #expect(values["name"] as? String == "x")
        #expect(values["loud"] as? Bool == true)
        #expect(drift.onQueue { drift.server.submit([:], in: "kit.none") } == false)
    }

    // MARK: Keys

    @Test("A feature's command is listed with the key the keys file gives it")
    func keys() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        var kit = Self.kit
        kit["commands"] = [["id": "kit.go", "title": "Go"], ["id": "kit.stop", "title": "Stop"]]
        #expect(outcome(try client.ask("feature.register", kit)) == "ok")
        let commands = try #require(result(try client.ask("app.commands"))["commands"] as? [[String: Any]])
        let go = try #require(commands.first { $0["id"] as? String == "kit.go" })
        #expect(go["key"] as? String == "cmd+ctrl+g")
        #expect(go["feature"] as? String == "kit")
        let stop = try #require(commands.first { $0["id"] as? String == "kit.stop" })
        #expect(stop["key"] == nil, "one with no key says none")
    }

    // MARK: Settings

    @Test("A feature is told its settings when it registers, and again when they change, and only then")
    func settings() throws {
        let drift = try ListeningDrift()
        drift.onQueue { drift.server.setFeatureSettings(["kit": ["greeting": .string("hello"), "limit": .number(5)]]) }
        let client = try drift.client()
        let registered = try client.ask("feature.register", Self.kit)
        let told = try #require(result(registered)["settings"] as? [String: Any])
        #expect(told["greeting"] as? String == "hello")
        #expect(told["limit"] as? Int == 5)

        // Another feature's change is not this one's to hear of; its
        // own is.
        drift.onQueue {
            drift.server.setFeatureSettings(["kit": ["greeting": .string("hello"), "limit": .number(5)], "other": ["x": .bool(true)]])
            drift.server.setFeatureSettings(["kit": ["greeting": .string("hej"), "limit": .number(5)], "other": ["x": .bool(true)]])
        }
        let event = try client.event()
        #expect(event["event"] as? String == "settings.changed")
        #expect(event["feature"] as? String == "kit")
        #expect((event["settings"] as? [String: Any])?["greeting"] as? String == "hej")
        // Nothing else was said: the next thing it hears is its answer.
        #expect(outcome(try client.ask("app.say", ["text": "x"])) == "ok")
    }

    @Test("feature.toml declares a feature's settings, and the settings file gives its own values in their place")
    func settingsResolved() throws {
        let folder = URL(fileURLWithPath: "/tmp/drift-features-\(UUID().uuidString.prefix(8))")
        defer { try? FileManager.default.removeItem(at: folder) }
        let kit = folder.appendingPathComponent("kit-folder")
        try FileManager.default.createDirectory(at: kit, withIntermediateDirectories: true)
        try Data("""
        id = "kit"
        run = ["python3", "kit.py"]

        [settings]
        greeting = "hello"
        limit = 5
        loud = false
        tags = ["a"]
        """.utf8).write(to: kit.appendingPathComponent("feature.toml"))
        let found = FeatureFolder(directory: folder).programs()
        #expect(found.problems.isEmpty)
        let program = try #require(found.programs.first)
        #expect(program.name == "kit-folder")
        #expect(program.id == "kit", "what it calls itself, which is what its settings are under")
        #expect(program.settings["greeting"] == .string("hello"))
        #expect(program.settings["limit"] == .integer(5))

        // With no file, the defaults.
        let defaults = FeatureSettings.resolve(programs: found.programs, file: nil)
        #expect(defaults.problems.isEmpty)
        #expect(defaults.settings == ["kit": [
            "greeting": .string("hello"), "limit": .number(5), "loud": .bool(false), "tags": .array([.string("a")]),
        ]])

        // The file's values take the defaults' places; what is not the
        // kind of thing the default is, and what the feature does not
        // declare, is said and left out. A feature drift does not
        // start has what the file gives it, as it is.
        let file = TOMLDocument.parse("""
        [features.kit]
        greeting = "hej"
        limit = "many"
        colour = "red"

        [features.by-hand]
        depth = 2
        """)
        let resolved = FeatureSettings.resolve(programs: found.programs, file: file)
        #expect(resolved.settings["kit"] == [
            "greeting": .string("hej"), "limit": .number(5), "loud": .bool(false), "tags": .array([.string("a")]),
        ])
        #expect(resolved.settings["by-hand"] == ["depth": .number(2)])
        #expect(resolved.problems.map(\.line) == [3, 4])
        #expect(resolved.problems.first?.message.contains("limit") == true)
        #expect(resolved.problems.last?.message.contains("colour") == true)

        // The settings file's own reading does not call a feature's
        // table a mistake.
        #expect(Settings(file: file).diagnostics.isEmpty)
        #expect(Settings(file: TOMLDocument.parse("[features]\nkit = 1\n")).diagnostics.count == 1, "a feature's settings are in its own table")
    }

    @Test("A feature with no id of its own in feature.toml is known by its folder's name")
    func idFromFolder() throws {
        let folder = URL(fileURLWithPath: "/tmp/drift-features-\(UUID().uuidString.prefix(8))")
        defer { try? FileManager.default.removeItem(at: folder) }
        let kit = folder.appendingPathComponent("notes")
        try FileManager.default.createDirectory(at: kit, withIntermediateDirectories: true)
        try Data("run = [\"./notes\"]\n[settings]\nwide = true\n".utf8).write(to: kit.appendingPathComponent("feature.toml"))
        let program = try #require(FeatureFolder(directory: folder).programs().programs.first)
        #expect(program.id == "notes")
        #expect(FeatureSettings.resolve(programs: [program], file: nil).settings == ["notes": ["wide": .bool(true)]])
    }
}

/// A panel as a window shows it, when it is a tree, a table, or a form.
@Suite("A feature's tree, table, and form in a window")
struct FeaturePanelKindsTests {
    private typealias Item = Features.Item

    private static var tree: Features.Panel {
        Features.Panel(id: "kit.tree", title: "Tree", feature: "kit", kind: .tree, items: [
            Item(id: "src", title: "src", detail: "", children: [
                Item(id: "main", title: "main.py", detail: "2"),
                Item(id: "lib", title: "lib", detail: "", children: [Item(id: "util", title: "util.py", detail: "")]),
            ], open: true),
            Item(id: "docs", title: "docs", detail: "", children: [Item(id: "plan", title: "PLAN.md", detail: "")]),
            Item(id: "readme", title: "README", detail: ""),
        ])
    }

    @Test("A tree shows the rows under each row that is open, each a step further in")
    func treeRows() {
        var list = FeatureList()
        list.show(Self.tree)
        #expect(list.lines.map(\.item.id) == ["src", "main", "lib", "docs", "readme"])
        #expect(list.lines.map(\.depth) == [0, 1, 1, 0, 0])
        // Open, closed, and with nothing under it.
        #expect(list.lines.map(\.opens) == [true, nil, false, false, nil])
        #expect(list.items.map(\.id) == ["src", "main", "lib", "docs", "readme"], "the rows are what is chosen from")
    }

    @Test("A row is opened and closed by a person, and stays as they left it when the feature sets the tree again")
    func opening() {
        var list = FeatureList()
        list.show(Self.tree)
        list.select(2)
        list.open()
        #expect(list.lines.map(\.item.id) == ["src", "main", "lib", "util", "docs", "readme"])
        #expect(list.selected?.id == "lib")
        // Opening what is open goes into it; closing a row with nothing
        // to close goes to the row it is under.
        list.open()
        #expect(list.selected?.id == "util")
        list.close()
        #expect(list.selected?.id == "lib")
        list.close()
        #expect(list.lines.map(\.item.id) == ["src", "main", "lib", "docs", "readme"])
        list.close()
        #expect(list.selected?.id == "src", "closed already: on to what it is under")
        list.close()
        #expect(list.lines.map(\.item.id) == ["src", "docs", "readme"])
        #expect(list.selected?.id == "src")

        // The feature says the tree again, with src open as before: a
        // person closed it, and closed it stays.
        list.show(Self.tree)
        #expect(list.lines.map(\.item.id) == ["src", "docs", "readme"])
        list.toggle()
        #expect(list.lines.map(\.item.id) == ["src", "main", "lib", "docs", "readme"])

        // Another panel starts as its feature says.
        var other = Self.tree
        other.id = "kit.other"
        list.select(0)
        list.close()
        list.show(other)
        #expect(list.lines.map(\.item.id) == ["src", "main", "lib", "docs", "readme"])
    }

    @Test("A table has its columns' names and a row of cells for each item")
    func table() {
        var panel = Features.Panel(id: "kit.table", title: "Table", feature: "kit", kind: .table, items: [
            Item(id: "a", title: "a.py", detail: "", cells: ["a.py", "12"]),
            Item(id: "b", title: "b.py", detail: "", cells: ["b.py", ""]),
        ])
        panel.columns = ["Name", "Size"]
        var list = FeatureList()
        list.show(panel)
        #expect(list.columns == ["Name", "Size"])
        #expect(list.lines.map(\.item.cells) == [["a.py", "12"], ["b.py", ""]])
        list.move(by: 1)
        #expect(list.selected?.id == "b")
        // Only a table has columns.
        list.show(Self.tree)
        #expect(list.columns.isEmpty)
    }

    private static func form(name: String = "x") -> Features.Panel {
        var panel = Features.Panel(id: "kit.form", title: "Form", feature: "kit", kind: .form)
        panel.fields = [
            Features.Field(id: "name", label: "Name", kind: .text, value: .string(name)),
            Features.Field(id: "loud", label: "Loud", kind: .check, value: .bool(false)),
            Features.Field(id: "size", label: "Size", kind: .choice, value: .string("small"), options: ["small", "large"]),
        ]
        panel.submit = "Save"
        return panel
    }

    @Test("A form holds what its feature gave each field until a person changes it, and that is what is submitted")
    func form() {
        var list = FeatureList()
        list.show(Self.form())
        #expect(list.fields.map(\.id) == ["name", "loud", "size"])
        #expect(list.submitTitle == "Save")
        #expect(list.values == ["name": .string("x"), "loud": .bool(false), "size": .string("small")])
        #expect(list.items.isEmpty, "a form has no rows")

        list.set(.string("typed"), for: "name")
        list.set(.bool(true), for: "loud")
        list.set(.string("large"), for: "size")
        #expect(list.values == ["name": .string("typed"), "loud": .bool(true), "size": .string("large")])

        // What a field cannot hold, it does not take.
        list.set(.string("huge"), for: "size")
        list.set(.string("yes"), for: "loud")
        list.set(.bool(true), for: "name")
        list.set(.string("x"), for: "nothing")
        #expect(list.values == ["name": .string("typed"), "loud": .bool(true), "size": .string("large")])
    }

    @Test("What a person has typed stays when the feature sets the form again, unless the feature changed that field")
    func formKept() {
        var list = FeatureList()
        list.show(Self.form())
        list.set(.string("typed"), for: "name")
        list.set(.bool(true), for: "loud")
        list.show(Self.form())
        #expect(list.values["name"] == .string("typed"))
        // The feature gives the field something new: that is what it holds.
        list.show(Self.form(name: "from the feature"))
        #expect(list.values["name"] == .string("from the feature"))
        #expect(list.values["loud"] == .bool(true), "the others are as the person left them")
    }
}
